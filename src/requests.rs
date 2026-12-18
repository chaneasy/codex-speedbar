//! Session-local request numbers, never raw thread, turn or response IDs.
use std::{collections::VecDeque, sync::Arc};

pub const LIMIT: usize = 100;
#[derive(Clone, Debug, Default)]
pub struct Request {
    pub number: usize,
    pub task: usize,
    pub turn: Option<usize>,
    pub model: Arc<str>,
    pub end: i64,
    pub ms: Option<i64>,
    pub decode: Option<f64>,
    pub input: i64,
    pub cached: Option<i64>,
    pub output: i64,
    pub reasoning: Option<i64>,
}
impl Request {
    pub fn speed(&self) -> Option<f64> {
        self.ms
            .filter(|_| self.output > 0)
            .map(|t| self.output as f64 * 1000. / t as f64)
    }
    pub fn tokens(&self) -> i64 {
        self.input + self.output
    }
    pub fn hit(&self) -> Option<f64> {
        self.cached
            .filter(|_| self.input > 0)
            .map(|n| n as f64 * 100. / self.input as f64)
    }
}
#[derive(Clone, Debug, Default)]
pub struct Task {
    pub samples: usize,
    pub input: i64,
    pub output: i64,
    pub cache_input: i64,
    pub cached: i64,
    pub partial: bool,
}
#[derive(Clone, Debug, Default)]
pub struct Details {
    pub rows: VecDeque<Request>,
    pub tasks: Vec<Task>,
}
impl Details {
    pub fn record(&mut self, r: Request) {
        if self.tasks.len() <= r.task {
            self.tasks.resize_with(r.task + 1, Task::default);
        }
        let t = &mut self.tasks[r.task];
        t.samples += 1;
        t.input += r.input;
        t.output += r.output;
        if let Some(n) = r.cached {
            t.cached += n;
            t.cache_input += r.input;
        } else {
            t.partial = true;
        }
        // Children are scanned after the root. Evict by event time, not file order.
        if self.rows.len() == LIMIT {
            if self.rows[0].end > r.end {
                return;
            }
            self.rows.pop_front();
        }
        if self.rows.back().is_none_or(|last| last.end <= r.end) {
            self.rows.push_back(r);
            return;
        }
        let i = self.rows.partition_point(|old| old.end <= r.end);
        self.rows.insert(i, r);
    }
}
