//! Supervision of the services.

use alloc::vec::Vec;

use vekotia_manifest::{Grant, Manifest, Restart, Service};
use vekotia_rt::abi::{ExitStatus, Handle, Message, label as kernel_label};
use vekotia_rt::io::IoPorts;
use vekotia_rt::ipc::{self, Receiver, Sender};
use vekotia_rt::process::{self, Process};
use vekotia_rt::service::{State, StatusEntry, label};
use vekotia_rt::{Error, Result, log, time};

/// Pending events (service requests and exit notifications).
const EVENT_CAPACITY: usize = 64;
/// Pending requests in a service inbox.
const INBOX_CAPACITY: usize = 16;
/// Time a service gets to exit after a stop request.
const STOP_TIMEOUT_MS: u64 = 1000;

/// A service and its supervision state.
struct Supervised {
    state: State,
    /// Kept by the manager so that the inbox survives restarts.
    inbox_sender: Sender,
    inbox: Receiver,
    grants: Vec<IoPorts>,
    process: Option<Process>,
    pid: u64,
    restarts: u32,
    last_exit: Option<ExitStatus>,
}

/// The service manager.
pub struct Manager {
    manifest: Manifest,
    services: Vec<Supervised>,
    events_sender: Sender,
    events: Receiver,
    stopping: bool,
}

impl Manager {
    /// Creates the inboxes and capabilities of every service.
    pub fn new(manifest: Manifest, ports: IoPorts) -> Result<Self> {
        let (events_sender, events) = ipc::channel(EVENT_CAPACITY)?;
        let mut services = Vec::with_capacity(manifest.services.len());
        for service in &manifest.services {
            let (inbox_sender, inbox) = ipc::channel(INBOX_CAPACITY)?;
            let grants = service
                .grants
                .iter()
                .map(|grant| match *grant {
                    Grant::IoPorts { first, count } => ports.grant(first, count),
                })
                .collect::<Result<_>>()?;
            services.push(Supervised {
                state: State::Waiting,
                inbox_sender,
                inbox,
                grants,
                process: None,
                pid: 0,
                restarts: 0,
                last_exit: None,
            });
        }
        Ok(Self {
            manifest,
            services,
            events_sender,
            events,
            stopping: false,
        })
    }

    fn spec(&self, index: usize) -> &Service {
        &self.manifest.services[index]
    }

    /// Starts the services and supervises them until a shutdown.
    pub fn run(&mut self) -> ! {
        self.start_ready_services();
        loop {
            match self.events.recv() {
                Ok(event) => self.handle(&event),
                Err(error) => log!("cannot receive events: {error}"),
            }
        }
    }

    /// Index of the service a message comes from, from its badge.
    fn sender_of(&self, message: &Message) -> Option<usize> {
        let index = usize::try_from(message.badge.checked_sub(1)?).ok()?;
        (index < self.services.len()).then_some(index)
    }

    fn handle(&mut self, event: &Message) {
        let Some(index) = self.sender_of(event) else {
            log!("ignoring a message with unknown badge {}", event.badge);
            return;
        };
        match event.label {
            kernel_label::PROCESS_EXITED => self.on_exit(index, event),
            label::READY => self.on_ready(index),
            label::STATUS_REQUEST => self.send_status(index),
            label::SHUTDOWN_REQUEST => {
                log!("shutdown requested by {}", self.spec(index).name);
                self.shutdown(event.words[0] != 0)
            }
            other => log!("ignoring request {other} from {}", self.spec(index).name),
        }
    }

    /// Starts every waiting service whose requirements are running.
    fn start_ready_services(&mut self) {
        if self.stopping {
            return;
        }
        for position in 0..self.manifest.start_order.len() {
            let index = self.manifest.start_order[position];
            let requirements_met = self
                .spec(index)
                .requires
                .iter()
                .all(|&r| self.services[r].state == State::Running);
            if self.services[index].state == State::Waiting && requirements_met {
                self.start(index);
            }
        }
    }

    /// Starts a process for service `index`.
    fn start(&mut self, index: usize) {
        match self.spawn(index) {
            Ok(child) => {
                let service = &mut self.services[index];
                service.pid = child.id();
                service.process = Some(child);
                service.state = State::Starting;
            }
            Err(error) => {
                log!("cannot start {}: {error}", self.spec(index).name);
                self.services[index].state = State::Failed;
            }
        }
    }

    fn spawn(&self, index: usize) -> Result<Process> {
        let spec = self.spec(index);
        let badge = index as u64 + 1;
        let manager = self.events_sender.badged(badge)?;
        let dependencies = spec
            .requires
            .iter()
            .map(|&r| self.services[r].inbox_sender.badged(badge))
            .collect::<Result<Vec<_>>>()?;
        let service = &self.services[index];

        let mut handles: Vec<Handle> = Vec::new();
        handles.push(manager.handle());
        handles.push(service.inbox.handle());
        handles.extend(dependencies.iter().map(Sender::handle));
        handles.extend(service.grants.iter().map(IoPorts::handle));
        // The temporary handles are closed when dropped; the child has its
        // own copies.
        process::spawn(&spec.program, &spec.name, &handles, Some(&manager))
    }

    fn on_ready(&mut self, index: usize) {
        if self.services[index].state != State::Starting {
            return;
        }
        self.services[index].state = State::Running;
        log!("{} is ready", self.spec(index).name);
        self.start_ready_services();
    }

    fn on_exit(&mut self, index: usize, event: &Message) {
        let Some(status) = ExitStatus::from_words([event.words[1], event.words[2]]) else {
            return;
        };
        let service = &mut self.services[index];
        if service.process.is_none() || service.pid != event.words[0] {
            return; // an earlier instance
        }
        service.process = None;
        service.last_exit = Some(status);

        let spec = &self.manifest.services[index];
        let wanted = match spec.restart {
            Restart::Never => false,
            Restart::OnFailure => !status.is_success(),
            Restart::Always => true,
        };
        if self.stopping || service.state == State::Stopping {
            service.state = State::Exited;
        } else if wanted && service.restarts < spec.max_restarts {
            service.restarts += 1;
            log!(
                "{} ended ({}), restart {}/{}",
                spec.name,
                Status(status),
                service.restarts,
                spec.max_restarts
            );
            self.start(index);
        } else if status.is_success() {
            service.state = State::Exited;
            log!("{} finished", spec.name);
        } else {
            service.state = State::Failed;
            let reason = if wanted { ", giving up" } else { "" };
            log!("{} failed ({}){reason}", spec.name, Status(status));
        }
    }

    fn status_entries(&self) -> impl Iterator<Item = StatusEntry> + '_ {
        self.services
            .iter()
            .enumerate()
            .map(|(index, service)| StatusEntry {
                index: index as u32,
                name: self.spec(index).name.clone(),
                state: service.state,
                restarts: service.restarts,
                pid: service.pid,
                last_exit: service.last_exit,
            })
    }

    fn send_status(&self, index: usize) {
        let inbox = &self.services[index].inbox_sender;
        let mut count = 0;
        for entry in self.status_entries() {
            if inbox.send(&entry.to_message()).is_err() {
                return;
            }
            count += 1;
        }
        let _ = inbox.send(&Message::new(label::STATUS_END).with(0, count));
    }

    /// Logs the status table.
    fn log_status(&self) {
        log!(
            "{:<12} {:<9} {:>8}  last exit",
            "service",
            "state",
            "restarts"
        );
        for entry in self.status_entries() {
            match entry.last_exit {
                Some(status) => log!(
                    "{:<12} {:<9} {:>8}  {}",
                    entry.name,
                    entry.state.as_str(),
                    entry.restarts,
                    Status(status)
                ),
                None => log!(
                    "{:<12} {:<9} {:>8}  -",
                    entry.name,
                    entry.state.as_str(),
                    entry.restarts
                ),
            }
        }
    }

    /// Stops every service, dependents first, then the machine.
    fn shutdown(&mut self, success: bool) -> ! {
        self.stopping = true;
        for position in (0..self.manifest.start_order.len()).rev() {
            let index = self.manifest.start_order[position];
            if self.services[index].process.is_some() {
                self.stop(index);
            }
        }
        self.log_status();
        log!("all services stopped");
        let _ = process::shutdown(success);
        log!("shutdown refused");
        process::exit(1)
    }

    /// Asks service `index` to stop, and kills it if it does not exit in
    /// time. Other events received meanwhile are handled.
    fn stop(&mut self, index: usize) {
        let name = self.spec(index).name.clone();
        log!("stopping {name}");
        self.services[index].state = State::Stopping;
        let _ = self.services[index]
            .inbox_sender
            .send(&Message::new(label::STOP));

        let deadline = time::uptime_ms() + STOP_TIMEOUT_MS;
        let mut killed = false;
        while self.services[index].process.is_some() {
            let now = time::uptime_ms();
            let timeout = if killed {
                u64::MAX
            } else {
                deadline.saturating_sub(now)
            };
            match self.events.recv_timeout(timeout) {
                Ok(event) if event.label == kernel_label::PROCESS_EXITED => {
                    if let Some(sender) = self.sender_of(&event) {
                        self.on_exit(sender, &event);
                    }
                }
                Ok(_) => {}
                Err(Error::TimedOut | Error::Empty) if !killed => {
                    log!("{name} did not stop in time, killing it");
                    if let Some(process) = &self.services[index].process {
                        let _ = process.kill();
                    }
                    killed = true;
                }
                Err(error) => {
                    log!("cannot wait for {name}: {error}");
                    return;
                }
            }
        }
    }
}

/// Human-readable exit status.
struct Status(ExitStatus);

impl core::fmt::Display for Status {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match self.0 {
            ExitStatus::Exited(code) => write!(f, "exit code {code}"),
            ExitStatus::Killed => f.write_str("killed"),
            ExitStatus::Faulted(14) => f.write_str("page fault"),
            ExitStatus::Faulted(vector) => write!(f, "CPU exception {vector}"),
        }
    }
}
