//! Protocol between the service manager (init) and the services.
//!
//! Each service starts with these handles:
//!
//! | Handle | Object |
//! |--------|--------|
//! | 0 | Sender to the manager, badged with the service's identity |
//! | 1 | Receiver of the service's inbox |
//! | 2… | Senders to the inboxes of the required services, in manifest order, then the granted capabilities, in manifest order |
//!
//! The inbox outlives the process: when a service is restarted, its
//! clients keep their senders and the new instance receives the pending
//! messages. Messages sent by the manager carry badge 0; clients get
//! senders badged with their own identity.

use alloc::string::String;
use alloc::vec::Vec;

use vekotia_abi::{ExitStatus, Handle, Message};

use crate::ipc::{Receiver, Sender};
use crate::{Result, process};

/// Message labels.
pub mod label {
    /// Service → manager: initialisation is complete; dependent services
    /// may start.
    pub const READY: u64 = 1;
    /// Service → manager: asks for the state of every service, sent back
    /// to the inbox as [`STATUS_ENTRY`] messages and a [`STATUS_END`].
    pub const STATUS_REQUEST: u64 = 2;
    /// Service → manager: asks to stop the system. `words[0]` is 1 for a
    /// successful shutdown, 0 for a failure.
    pub const SHUTDOWN_REQUEST: u64 = 3;
    /// Manager → service: stop now. The service must exit promptly; it is
    /// killed otherwise.
    pub const STOP: u64 = 0x100;
    /// Manager → service: one entry of the status table, see
    /// [`StatusEntry`](super::StatusEntry).
    pub const STATUS_ENTRY: u64 = 0x101;
    /// Manager → service: end of the status table; `words[0]` is the
    /// number of entries.
    pub const STATUS_END: u64 = 0x102;
}

/// Badge of the messages sent by the manager.
pub const MANAGER_BADGE: u64 = 0;

/// Handle of the sender to the manager.
pub const MANAGER_HANDLE: Handle = 0;
/// Handle of the inbox.
pub const INBOX_HANDLE: Handle = 1;

/// Handle of the `n`-th extra object: required services first, then
/// grants.
pub const fn extra_handle(n: u32) -> Handle {
    2 + n
}

/// Life cycle of a supervised service.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum State {
    /// Waiting for the services it requires to be running.
    Waiting = 0,
    /// Started, not ready yet.
    Starting = 1,
    /// Ready and running.
    Running = 2,
    /// Asked to stop.
    Stopping = 3,
    /// Ended and not restarted, cleanly or on request.
    Exited = 4,
    /// Ended abnormally and not restarted, possibly after exhausting its
    /// restarts.
    Failed = 5,
}

impl State {
    /// Decodes a state.
    pub const fn from_u64(value: u64) -> Option<Self> {
        Some(match value {
            0 => Self::Waiting,
            1 => Self::Starting,
            2 => Self::Running,
            3 => Self::Stopping,
            4 => Self::Exited,
            5 => Self::Failed,
            _ => return None,
        })
    }

    /// Name, for display.
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Waiting => "waiting",
            Self::Starting => "starting",
            Self::Running => "running",
            Self::Stopping => "stopping",
            Self::Exited => "exited",
            Self::Failed => "failed",
        }
    }
}

/// State of one service, as reported by the manager.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StatusEntry {
    /// Position in the manifest.
    pub index: u32,
    /// Name, truncated to 8 bytes.
    pub name: String,
    /// State.
    pub state: State,
    /// Restarts so far.
    pub restarts: u32,
    /// Identifier of the current or last process, 0 if never started.
    pub pid: u64,
    /// How the last process ended.
    pub last_exit: Option<ExitStatus>,
}

impl StatusEntry {
    /// Encodes the entry in a [`label::STATUS_ENTRY`] message.
    pub fn to_message(&self) -> Message {
        let last_exit = match self.last_exit {
            None => 0,
            Some(status) => {
                let [kind, detail] = status.to_words();
                (kind + 1) << 56 | (detail & ((1 << 56) - 1))
            }
        };
        let mut name = [0; 8];
        let len = self.name.len().min(8);
        name[..len].copy_from_slice(&self.name.as_bytes()[..len]);
        Message::new(label::STATUS_ENTRY)
            .with(0, u64::from(self.index))
            .with(1, self.state as u64 | u64::from(self.restarts) << 8)
            .with(2, self.pid)
            .with(3, last_exit)
            .with(4, u64::from_le_bytes(name))
    }

    /// Decodes a [`label::STATUS_ENTRY`] message.
    pub fn from_message(message: &Message) -> Option<Self> {
        if message.label != label::STATUS_ENTRY {
            return None;
        }
        let [index, state, pid, last_exit, name] = message.words;
        let last_exit = match last_exit >> 56 {
            0 => None,
            kind => Some(ExitStatus::from_words([
                kind - 1,
                last_exit & ((1 << 56) - 1),
            ])?),
        };
        let name = name.to_le_bytes();
        let len = name.iter().position(|&b| b == 0).unwrap_or(8);
        Some(Self {
            index: index as u32,
            name: String::from_utf8_lossy(&name[..len]).into(),
            state: State::from_u64(state & 0xff)?,
            restarts: (state >> 8) as u32,
            pid,
            last_exit,
        })
    }
}

/// The connection of a service to the manager.
#[derive(Debug)]
pub struct Service {
    manager: Sender,
    inbox: Receiver,
}

impl Service {
    /// Takes the handles the manager gives every service.
    pub fn connect() -> Self {
        Self {
            manager: Sender::from_handle(MANAGER_HANDLE),
            inbox: Receiver::from_handle(INBOX_HANDLE),
        }
    }

    /// Sender to the inbox of the `n`-th required service.
    pub fn dependency(&self, n: u32) -> Sender {
        Sender::from_handle(extra_handle(n))
    }

    /// The inbox, where clients and the manager send requests.
    pub fn inbox(&self) -> &Receiver {
        &self.inbox
    }

    /// Tells the manager that the service is ready.
    pub fn ready(&self) -> Result<()> {
        self.manager.send(&Message::new(label::READY))
    }

    /// Asks the manager for the state of every service. Other messages
    /// arriving in the inbox meanwhile are dropped.
    pub fn request_status(&self) -> Result<Vec<StatusEntry>> {
        self.manager.send(&Message::new(label::STATUS_REQUEST))?;
        let mut entries = Vec::new();
        loop {
            let message = self.inbox.recv()?;
            if message.badge != MANAGER_BADGE {
                continue;
            }
            match message.label {
                label::STATUS_ENTRY => entries.extend(StatusEntry::from_message(&message)),
                label::STATUS_END => return Ok(entries),
                _ => {}
            }
        }
    }

    /// Asks the manager to stop the system.
    pub fn request_shutdown(&self, success: bool) -> Result<()> {
        self.manager
            .send(&Message::new(label::SHUTDOWN_REQUEST).with(0, u64::from(success)))
    }

    /// Returns `true` if `message` is a stop request from the manager.
    pub fn is_stop(message: &Message) -> bool {
        message.label == label::STOP && message.badge == MANAGER_BADGE
    }

    /// Waits until the manager asks the service to stop, then exits.
    pub fn wait_for_stop(&self) -> ! {
        loop {
            match self.inbox.recv() {
                Ok(message) if Self::is_stop(&message) => process::exit(0),
                Ok(_) => {}
                Err(_) => process::exit(0),
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn status_entries_round_trip() {
        let entry = StatusEntry {
            index: 3,
            name: "selftest".into(),
            state: State::Failed,
            restarts: 2,
            pid: 17,
            last_exit: Some(ExitStatus::Faulted(14)),
        };
        assert_eq!(StatusEntry::from_message(&entry.to_message()), Some(entry));
    }
}
