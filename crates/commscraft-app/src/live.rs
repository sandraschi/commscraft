//! Owns the background listeners and the scheduler for the lifetime of the window.

use std::collections::BTreeMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

use commscraft_core::listeners::{
    missing_config, run_listener, run_scheduler, ListenerState, ListenerStatus, OnChange,
    StatusBoard, LIVE_KINDS,
};
use commscraft_core::{AdapterKind, CommsEngine};
use tokio::sync::Notify;
use tokio::task::JoinHandle;

use crate::desktop::{run_approval_watch, run_notifier, Flags};

#[derive(Default)]
pub struct LiveHub {
    board: StatusBoard,
    tasks: BTreeMap<AdapterKind, JoinHandle<()>>,
    scheduler: Option<JoinHandle<()>>,
    notifier: Option<JoinHandle<()>>,
    approvals: Option<JoinHandle<()>>,
    pub flags: Arc<Flags>,
    wake: Arc<Notify>,
    /// Set by the background tasks when there is something new to show.
    dirty: Arc<AtomicBool>,
    ctx: Option<egui::Context>,
}

impl LiveHub {
    /// Give background tasks a way to wake the window.
    pub fn attach(&mut self, ctx: egui::Context) {
        self.ctx = Some(ctx);
    }

    pub fn repaint_handle(&self) -> Option<egui::Context> {
        self.ctx.clone()
    }

    fn on_change(&self) -> OnChange {
        let dirty = Arc::clone(&self.dirty);
        let ctx = self.ctx.clone();
        let wake = Arc::clone(&self.wake);
        Arc::new(move || {
            wake.notify_one();
            dirty.store(true, Ordering::Relaxed);
            if let Some(ctx) = &ctx {
                ctx.request_repaint();
            }
        })
    }

    pub fn take_dirty(&self) -> bool {
        self.dirty.swap(false, Ordering::Relaxed)
    }

    pub fn start_scheduler(&mut self, engine: &Arc<CommsEngine>, rt: &tokio::runtime::Runtime) {
        if self.scheduler.is_none() {
            self.scheduler = Some(rt.spawn(run_scheduler(Arc::clone(engine), self.on_change())));
            self.notifier = Some(rt.spawn(run_notifier(
                Arc::clone(engine),
                Arc::clone(&self.flags),
                Arc::clone(&self.wake),
            )));
            self.approvals = Some(rt.spawn(run_approval_watch(
                Arc::clone(engine),
                Arc::clone(&self.flags),
                self.on_change(),
            )));
        }
    }

    pub fn start_configured(&mut self, engine: &Arc<CommsEngine>, rt: &tokio::runtime::Runtime) {
        for kind in LIVE_KINDS {
            if missing_config(&engine.config, kind).is_none() {
                self.start(kind, engine, rt);
            }
        }
    }

    pub fn start(
        &mut self,
        kind: AdapterKind,
        engine: &Arc<CommsEngine>,
        rt: &tokio::runtime::Runtime,
    ) {
        self.stop(kind);
        let task = run_listener(
            Arc::clone(engine),
            kind,
            self.board.clone(),
            self.on_change(),
        );
        self.tasks.insert(kind, rt.spawn(task));
    }

    pub fn stop(&mut self, kind: AdapterKind) {
        if let Some(task) = self.tasks.remove(&kind) {
            task.abort();
        }
        self.board.set_state(kind, ListenerState::Off);
    }

    /// Stop everything, so it can be started again with another configuration.
    pub fn shutdown(&mut self) {
        for kind in LIVE_KINDS {
            self.stop(kind);
        }
        for task in [&mut self.scheduler, &mut self.notifier, &mut self.approvals] {
            if let Some(task) = task.take() {
                task.abort();
            }
        }
    }

    pub fn is_active(&self, kind: AdapterKind) -> bool {
        self.tasks.get(&kind).is_some_and(|t| !t.is_finished())
    }

    pub fn status(&self, kind: AdapterKind) -> ListenerStatus {
        self.board.get(kind)
    }
}

impl Drop for LiveHub {
    fn drop(&mut self) {
        for task in self
            .tasks
            .values()
            .chain(&self.scheduler)
            .chain(&self.notifier)
            .chain(&self.approvals)
        {
            task.abort();
        }
    }
}

/// One-line, human-readable state plus whether it is good, bad or neutral.
pub fn describe(status: &ListenerStatus) -> (String, Tone) {
    match &status.state {
        ListenerState::Off => (tla!("Off"), Tone::Neutral),
        ListenerState::NotConfigured { hint } => {
            (tlf!("Not set up: {hint}", "hint" => hint), Tone::Neutral)
        }
        ListenerState::Connecting => (tla!("Connecting..."), Tone::Warn),
        ListenerState::Connected => (
            match status.last_event_at {
                Some(t) => {
                    tlf!("Connected, last message {when}", "when" => t.with_timezone(&chrono::Local).format("%H:%M")
                    )
                }
                None => tla!("Connected"),
            },
            Tone::Good,
        ),
        ListenerState::Retrying { in_secs, error } => (
            tlf!("Retrying in {secs}s: {error}", "secs" => in_secs, "error" => error),
            Tone::Warn,
        ),
        ListenerState::Failed { error } => (tlf!("Stopped: {error}", "error" => error), Tone::Bad),
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tone {
    Good,
    Warn,
    Bad,
    Neutral,
}
