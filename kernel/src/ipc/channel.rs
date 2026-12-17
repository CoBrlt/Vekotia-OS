//! Bounded multi-producer, single-consumer message channels.

use alloc::collections::VecDeque;
use alloc::sync::Arc;
use core::fmt;
use core::sync::atomic::{AtomicBool, AtomicUsize, Ordering};

use super::Message;
use crate::sync::SpinLock;
use crate::task::{Wait, WaitError, WaitQueue};

struct Shared {
    queue: SpinLock<VecDeque<Message>>,
    capacity: usize,
    /// Woken when a message is queued or the last sender goes away.
    not_empty: WaitQueue,
    /// Woken when a message is taken or the receiver goes away.
    not_full: WaitQueue,
    senders: AtomicUsize,
    receiver_alive: AtomicBool,
}

/// Creates a channel holding at most `capacity` pending messages.
///
/// # Panics
///
/// Panics if `capacity` is 0.
pub fn channel(capacity: usize) -> (Sender, Receiver) {
    assert!(
        capacity > 0,
        "a channel needs room for at least one message"
    );
    let shared = Arc::new(Shared {
        queue: SpinLock::new(VecDeque::with_capacity(capacity)),
        capacity,
        not_empty: WaitQueue::new(),
        not_full: WaitQueue::new(),
        senders: AtomicUsize::new(1),
        receiver_alive: AtomicBool::new(true),
    });
    (
        Sender {
            shared: shared.clone(),
        },
        Receiver { shared },
    )
}

/// Errors when sending. The message is handed back.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SendError {
    /// The receiver is gone.
    Disconnected(Message),
    /// The channel is full (non-blocking send only).
    Full(Message),
    /// The channel stayed full until the sending thread was interrupted.
    Interrupted(Message),
}

/// Errors when receiving.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RecvError {
    /// No message is pending (non-blocking receive only).
    Empty,
    /// No message is pending and every sender is gone.
    Disconnected,
    /// No message arrived before the deadline.
    TimedOut,
    /// The receiving thread was interrupted.
    Interrupted,
}

/// Sending half of a channel. Can be cloned to share among producers.
pub struct Sender {
    shared: Arc<Shared>,
}

impl Sender {
    /// Queues `message`, blocking while the channel is full.
    pub fn send(&self, message: Message) -> Result<(), SendError> {
        self.send_with(message, Wait::FOREVER)
    }

    /// Queues `message` if the channel has room, without blocking.
    pub fn try_send(&self, message: Message) -> Result<(), SendError> {
        self.send_with(message, Wait::timeout_ms(0))
    }

    /// Queues `message`, blocking while the channel is full as allowed by
    /// `wait`.
    pub fn send_with(&self, message: Message, wait: Wait) -> Result<(), SendError> {
        let shared = &self.shared;
        let mut pending = Some(message);
        let mut disconnected = false;
        let outcome = shared.not_full.wait(
            || {
                if !shared.receiver_alive.load(Ordering::Acquire) {
                    disconnected = true;
                    return true;
                }
                let mut queue = shared.queue.lock();
                if queue.len() < shared.capacity {
                    queue.extend(pending.take());
                    true
                } else {
                    false
                }
            },
            wait,
        );
        match (pending, outcome) {
            (None, _) => {
                shared.not_empty.wake_one();
                Ok(())
            }
            (Some(message), _) if disconnected => Err(SendError::Disconnected(message)),
            (Some(message), Err(WaitError::TimedOut)) => Err(SendError::Full(message)),
            (Some(message), _) => Err(SendError::Interrupted(message)),
        }
    }
}

impl Clone for Sender {
    fn clone(&self) -> Self {
        self.shared.senders.fetch_add(1, Ordering::Relaxed);
        Self {
            shared: self.shared.clone(),
        }
    }
}

impl Drop for Sender {
    fn drop(&mut self) {
        if self.shared.senders.fetch_sub(1, Ordering::AcqRel) == 1 {
            self.shared.not_empty.wake_all();
        }
    }
}

impl fmt::Debug for Sender {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Sender").finish_non_exhaustive()
    }
}

/// Receiving half of a channel.
pub struct Receiver {
    shared: Arc<Shared>,
}

impl Receiver {
    /// Takes the oldest message, blocking while the channel is empty.
    /// Fails once the channel is empty and every sender is gone.
    pub fn recv(&self) -> Result<Message, RecvError> {
        self.recv_with(Wait::FOREVER)
    }

    /// Takes the oldest message without blocking.
    pub fn try_recv(&self) -> Result<Message, RecvError> {
        self.recv_with(Wait::timeout_ms(0))
            .map_err(|error| match error {
                RecvError::TimedOut => RecvError::Empty,
                other => other,
            })
    }

    /// Takes the oldest message, blocking while the channel is empty as
    /// allowed by `wait`.
    pub fn recv_with(&self, wait: Wait) -> Result<Message, RecvError> {
        let shared = &self.shared;
        let mut received = None;
        let outcome = shared.not_empty.wait(
            || {
                received = shared.queue.lock().pop_front();
                received.is_some() || shared.senders.load(Ordering::Acquire) == 0
            },
            wait,
        );
        match (received, outcome) {
            (Some(message), _) => {
                shared.not_full.wake_one();
                Ok(message)
            }
            (None, Ok(())) => Err(RecvError::Disconnected),
            (None, Err(WaitError::TimedOut)) => Err(RecvError::TimedOut),
            (None, Err(WaitError::Interrupted)) => Err(RecvError::Interrupted),
        }
    }
}

impl Drop for Receiver {
    fn drop(&mut self) {
        self.shared.receiver_alive.store(false, Ordering::Release);
        self.shared.not_full.wake_all();
    }
}

impl fmt::Debug for Receiver {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Receiver").finish_non_exhaustive()
    }
}

#[cfg(feature = "ktest")]
mod tests {
    use alloc::sync::Arc;
    use alloc::vec::Vec;
    use core::sync::atomic::{AtomicUsize, Ordering};

    use crate::ipc::{Message, Receiver, RecvError, SendError, Sender, channel};
    use crate::task::{self, Wait};

    crate::ktest!(
        fn messages_arrive_in_order() {
            let (tx, rx): (Sender, Receiver) = channel(4);
            let producer = task::spawn("producer", move || {
                for i in 0..100 {
                    tx.send(Message::new(i)).unwrap();
                }
            });
            for i in 0..100 {
                assert_eq!(rx.recv().unwrap().label, i);
            }
            producer.join();
            assert_eq!(rx.recv(), Err(RecvError::Disconnected));
        }
    );

    crate::ktest!(
        fn full_channel_blocks_the_sender() {
            let (tx, rx) = channel(2);
            let sent = Arc::new(AtomicUsize::new(0));
            let count = sent.clone();
            let producer = task::spawn("producer", move || {
                for i in 0..5 {
                    tx.send(Message::new(i)).unwrap();
                    count.fetch_add(1, Ordering::SeqCst);
                }
            });
            task::sleep_ms(30);
            assert_eq!(sent.load(Ordering::SeqCst), 2, "sender stops at capacity");
            for i in 0..5 {
                assert_eq!(rx.recv().unwrap().label, i);
            }
            producer.join();
            assert_eq!(sent.load(Ordering::SeqCst), 5);
        }
    );

    crate::ktest!(
        fn several_producers_share_a_channel() {
            let (tx, rx) = channel(8);
            let producers: Vec<_> = (0..4)
                .map(|p| {
                    let tx = tx.clone();
                    task::spawn("producer", move || {
                        for i in 0..50 {
                            tx.send(Message::new(p).with(0, i)).unwrap();
                        }
                    })
                })
                .collect();
            drop(tx);
            let mut per_producer = [0u64; 4];
            while let Ok(message) = rx.recv() {
                let p = message.label as usize;
                assert_eq!(
                    message.words[0], per_producer[p],
                    "per-producer order is kept"
                );
                per_producer[p] += 1;
            }
            assert_eq!(per_producer, [50; 4]);
            for producer in producers {
                producer.join();
            }
        }
    );

    crate::ktest!(
        fn dropped_receiver_fails_senders() {
            let (tx, rx) = channel(1);
            assert_eq!(rx.try_recv(), Err(RecvError::Empty));
            drop(rx);
            let message = Message::new(7);
            assert_eq!(tx.send(message), Err(SendError::Disconnected(message)));
        }
    );

    crate::ktest!(
        fn non_blocking_and_timed_operations() {
            let (tx, rx) = channel(1);
            assert_eq!(rx.recv_with(Wait::timeout_ms(20)), Err(RecvError::TimedOut));
            tx.try_send(Message::new(1)).unwrap();
            let second = Message::new(2);
            assert_eq!(tx.try_send(second), Err(SendError::Full(second)));
            assert_eq!(
                tx.send_with(second, Wait::timeout_ms(10)),
                Err(SendError::Full(second))
            );
            assert_eq!(rx.try_recv().unwrap().label, 1);
            drop(tx);
            assert_eq!(
                rx.recv_with(Wait::timeout_ms(10)),
                Err(RecvError::Disconnected)
            );
        }
    );

    crate::ktest!(
        fn interrupted_receiver_stops_waiting() {
            let (tx, rx) = channel(1);
            let receiver = task::spawn("receiver", move || {
                assert_eq!(
                    rx.recv_with(Wait::INTERRUPTIBLE),
                    Err(RecvError::Interrupted)
                );
            });
            task::sleep_ms(10);
            task::interrupt(receiver.id());
            receiver.join();
            assert!(matches!(
                tx.send(Message::new(0)),
                Err(SendError::Disconnected(_))
            ));
        }
    );

    crate::ktest!(
        fn request_reply_round_trips() {
            const ROUND_TRIPS: u64 = 1000;
            let (request_tx, request_rx) = channel(1);
            let (reply_tx, reply_rx) = channel(1);
            let server = task::spawn("echo-server", move || {
                while let Ok(request) = request_rx.recv() {
                    let reply = Message::new(request.label).with(0, request.words[0] * 2);
                    reply_tx.send(reply).unwrap();
                }
            });

            let start = crate::arch::timestamp();
            for i in 0..ROUND_TRIPS {
                request_tx.send(Message::new(1).with(0, i)).unwrap();
                assert_eq!(reply_rx.recv().unwrap().words[0], i * 2);
            }
            let cycles = (crate::arch::timestamp() - start) / ROUND_TRIPS;
            drop(request_tx);
            server.join();
            crate::info!(
                "{} round trips, {} cycles each on average",
                ROUND_TRIPS,
                cycles
            );
        }
    );
}
