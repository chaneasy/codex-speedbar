//! One blocking worker. Reads never queue behind animation frames. Invalidating
//! a generation on hide prevents a late result from resurfacing after a switch.
use crate::{platform, trend::Trend};
use speedbar::{Monitor, Snapshot, requests::Details};
use std::sync::Arc;
use std::{
    path::PathBuf,
    sync::mpsc::{self, Receiver, SyncSender},
    thread,
    time::{Duration, Instant},
};
struct Sample {
    epoch: u64,
    revision: u64,
    value: Snapshot,
    details: Option<Arc<Details>>,
    path: Option<PathBuf>,
}
struct Worker {
    request: SyncSender<(u64, bool)>,
    results: Receiver<Sample>,
}
impl Worker {
    fn start(home: PathBuf) -> Self {
        let (request, jobs) = mpsc::sync_channel(1);
        let (tx, results) = mpsc::channel();
        thread::spawn(move || {
            let mut monitor = Monitor::new(&home);
            while let Ok((epoch, inspect)) = jobs.recv() {
                let value = monitor.poll(chrono::Utc::now().timestamp_millis());
                let path = if value.no_selection || value.unavailable || value.catching_up {
                    None
                } else {
                    monitor.active_path().map(Into::into)
                };
                let details = (inspect && path.is_some()).then(|| monitor.details());
                if tx
                    .send(Sample {
                        epoch,
                        revision: monitor.revision(),
                        value,
                        path,
                        details,
                    })
                    .is_err()
                {
                    return;
                }
                platform::wake();
            }
        });
        Self { request, results }
    }
}
pub struct Sampler {
    worker: Option<Worker>,
    home: PathBuf,
    busy: bool,
    epoch: u64,
    visible: bool,
    last: Option<Instant>,
    dirty: bool,
    path: Option<PathBuf>,
    pub snapshot: Option<Snapshot>,
    pub details: Option<Arc<Details>>,
    pub revision: u64,
    pub trend: Trend,
}
impl Sampler {
    pub fn new(home: PathBuf) -> Self {
        Self {
            worker: None,
            home,
            busy: false,
            epoch: 0,
            visible: false,
            last: None,
            dirty: false,
            path: None,
            snapshot: None,
            details: None,
            revision: 0,
            trend: Trend::default(),
        }
    }
    pub fn request_details(&mut self) {
        self.last = None;
    }
    pub fn hide(&mut self) {
        if self.visible {
            self.visible = false;
            self.epoch += 1;
            self.last = None;
            self.snapshot = None;
            self.details = None;
            self.trend = Trend::default();
            self.dirty = false;
            if self.path.take().is_some() {
                platform::watch(None);
            }
        }
    }
    pub fn update(&mut self, now: Instant, inspect: bool) -> Option<Snapshot> {
        let mut update = None;
        if !self.visible {
            self.visible = true;
            update = Some(Snapshot::unselected());
        }
        let w = self
            .worker
            .get_or_insert_with(|| Worker::start(self.home.clone()));
        if let Ok(result) = w.results.try_recv() {
            self.busy = false;
            if result.epoch == self.epoch {
                self.trend
                    .observe(&result.value, now, self.path != result.path);
                self.details = if inspect { result.details } else { None };
                self.revision = result.revision;
                if self.path != result.path {
                    platform::watch(result.path.as_deref());
                    self.path = result.path;
                }
                if result.value.catching_up {
                    self.last = None;
                }
                if self.snapshot != Some(result.value) {
                    self.snapshot = Some(result.value);
                    update = self.snapshot;
                }
            }
        }
        self.dirty |= platform::changed();
        // Coalesce bursts. The slower scan also checks WAL changes and child logs.
        let delay = Duration::from_millis(if self.dirty { 80 } else { 500 });
        if !self.busy && self.last.is_none_or(|t| now.duration_since(t) >= delay) {
            if w.request.try_send((self.epoch, inspect)).is_ok() {
                self.busy = true;
                self.last = Some(now);
                self.dirty = false;
            } else {
                self.worker = None;
            }
        }
        update
    }
}
