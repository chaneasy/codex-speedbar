//! One layout, hit map and selection model shared by the two native windows.
use crate::sampler::Sampler;
use speedbar::{
    Snapshot,
    requests::{Details, Request},
    view::{compact, count, hit, seconds, time},
};
use std::{fmt::Write, sync::Arc};

mod layout;
use layout::Scene;
unsafe extern "C" {
    fn takePanelEvent(x: *mut i32, y: *mut i32) -> i32;
    fn showPanel(items: *const layout::Item, count: i32);
    fn hidePanel();
    fn exportPanel(bytes: *const u8, length: i32, json: i32) -> i32;
    #[cfg(target_os = "macos")]
    fn drawPanelFixture(dark: i32);
}
#[derive(Default, Clone, Copy, PartialEq, Eq)]
pub enum Tab {
    #[default]
    Overview,
    Requests,
    Tasks,
}
#[derive(Default, Clone, Copy, PartialEq, Eq)]
enum Sort {
    #[default]
    Time,
    Speed,
    Duration,
    Tokens,
}
#[derive(Clone, Copy)]
enum Action {
    Tab(Tab),
    Select(usize),
    Task(usize),
    Model,
    Group,
    Sort(Sort),
    Reset,
    Range,
    Prev,
    Next,
    Export(bool),
}
const PAGE: usize = 10;
#[derive(Default)]
pub struct Panel {
    pub open: bool,
    tab: Tab,
    sort: Sort,
    ascending: bool,
    grouped: bool,
    page: usize,
    pages: usize,
    selected: Option<usize>,
    task: Option<usize>,
    model: Option<Arc<str>>,
    range: usize,
    revision: u64,
    data: Option<Arc<Details>>,
    snapshot: Option<Snapshot>,
    dirty: bool,
    message: Option<bool>,
    scene: Scene,
}
impl Panel {
    pub fn close(&mut self) {
        if self.open {
            unsafe { hidePanel() };
            *self = Self::default();
        }
    }
    pub fn events(&mut self, sampler: &mut Sampler) {
        let (mut x, mut y) = (0, 0);
        let event = unsafe { takePanelEvent(&mut x, &mut y) };
        if event == 1 {
            sampler.request_details();
            self.open = true;
            self.dirty = true;
            return;
        }
        if !self.open {
            return;
        }
        let action = match event {
            2 => self.scene.pick(x, y),
            3 => Some(Action::Prev),
            4 => Some(Action::Next),
            5 => {
                self.close();
                sampler.details = None;
                None
            }
            _ => None,
        };
        if let Some(a) = action {
            self.apply(a);
        }
    }
    fn apply(&mut self, a: Action) {
        self.dirty = true;
        self.message = None;
        match a {
            Action::Tab(tab) => {
                if self.tab == Tab::Overview && tab == Tab::Requests {
                    self.reset();
                }
                self.tab = tab;
                self.page = 0;
            }
            Action::Select(n) => {
                if self.tab != Tab::Requests {
                    self.reset();
                    self.tab = Tab::Requests;
                }
                self.selected = Some(n);
            }
            Action::Task(i) => {
                self.reset();
                self.tab = Tab::Requests;
                self.task = Some(i);
            }
            Action::Prev => self.page = self.page.saturating_sub(1),
            Action::Next => self.page = (self.page + 1).min(self.pages.saturating_sub(1)),
            Action::Range => self.range = (self.range + 1) % 3,
            Action::Model => {
                if let Some(d) = &self.data {
                    let mut models: Vec<_> = d.rows.iter().map(|r| &r.model).collect();
                    models.sort_unstable();
                    models.dedup();
                    let i = self
                        .model
                        .as_ref()
                        .and_then(|m| models.iter().position(|v| *v == m))
                        .map_or(0, |i| i + 1);
                    self.model = models.get(i).map(|m| Arc::clone(m));
                }
                self.page = 0;
                self.selected = None;
            }
            Action::Group => {
                self.grouped = !self.grouped;
                self.page = 0;
            }
            Action::Sort(s) => {
                self.ascending = self.sort == s && !self.ascending;
                self.sort = s;
                self.page = 0;
            }
            Action::Reset => self.reset(),
            Action::Export(json) => {
                if let Some(d) = &self.data {
                    let rows = if self.tab == Tab::Requests {
                        self.filtered(d)
                    } else {
                        d.rows.iter().rev().collect()
                    };
                    if !rows.is_empty() {
                        let bytes = export(&rows, json);
                        // The modal save dialog consumes the buffer synchronously.
                        self.message = match unsafe {
                            exportPanel(bytes.as_ptr(), bytes.len() as i32, json.into())
                        } {
                            1 => Some(true),
                            -1 => Some(false),
                            _ => None,
                        };
                    }
                }
            }
        }
        if matches!(a, Action::Prev | Action::Next) {
            self.selected = None;
        }
    }
    fn reset(&mut self) {
        self.task = None;
        self.model = None;
        self.page = 0;
        self.selected = None;
        self.grouped = false;
        self.sort = Sort::Time;
        self.ascending = false;
    }
    fn filtered<'a>(&self, d: &'a Details) -> Vec<&'a Request> {
        let mut rows: Vec<_> = d
            .rows
            .iter()
            .rev()
            .filter(|r| {
                self.model.as_ref().is_none_or(|m| *m == r.model)
                    && self.task.is_none_or(|t| t == r.task)
            })
            .collect();
        rows.sort_by(|a, b| {
            if self.grouped {
                let g = a.task.cmp(&b.task).then(b.turn.cmp(&a.turn));
                if !g.is_eq() {
                    return g;
                }
            }
            let key = |r: &Request| match self.sort {
                Sort::Time => Some(r.end as f64),
                Sort::Speed => r.speed(),
                Sort::Duration => r.ms.map(|v| v as f64),
                Sort::Tokens => Some(r.tokens() as f64),
            };
            match (key(a), key(b)) {
                (Some(a), Some(b)) => {
                    if self.ascending {
                        a.total_cmp(&b)
                    } else {
                        b.total_cmp(&a)
                    }
                }
                (a, b) => b.is_some().cmp(&a.is_some()),
            }
        });
        rows
    }
    pub fn refresh(&mut self, sampler: &Sampler, zh: bool) {
        if !self.open {
            return;
        }
        if self.revision != sampler.revision || (self.data.is_some() && sampler.details.is_none()) {
            self.reset();
            self.message = None;
            self.revision = sampler.revision;
            self.dirty = true;
        }
        let same = match (&self.data, &sampler.details) {
            (Some(a), Some(b)) => Arc::ptr_eq(a, b),
            (None, None) => true,
            _ => false,
        };
        // Interpolated header speeds never enter this view. Repaint on settlement,
        // status changes and user input, independently of the icon frame clock.
        let mut snapshot = sampler.snapshot;
        if let Some(s) = &mut snapshot {
            s.live = 0.;
        }
        if !self.dirty && same && self.snapshot == snapshot {
            return;
        }
        self.data = sampler.details.clone();
        self.snapshot = snapshot;
        self.draw(zh);
    }
    fn draw(&mut self, zh: bool) {
        self.dirty = false;
        let mut scene = std::mem::take(&mut self.scene);
        scene.render(self, zh);
        // The native window immediately copies these fixed-size commands.
        unsafe { showPanel(scene.items.as_ptr(), scene.items.len() as i32) };
        self.scene = scene;
    }
    #[cfg(target_os = "macos")]
    pub fn fixture(tab: Tab, d: Details, s: Snapshot, zh: bool, dark: bool) {
        let mut p = Self {
            tab,
            data: (!s.unavailable && !s.no_selection && !s.catching_up).then(|| Arc::new(d)),
            snapshot: Some(s),
            ..Self::default()
        };
        p.draw(zh);
        unsafe { drawPanelFixture(dark.into()) };
    }
}
fn export(rows: &[&Request], json: bool) -> String {
    const COLUMNS: [&str; 14] = [
        "request",
        "task",
        "turn",
        "model",
        "start_ms",
        "end_ms",
        "duration_ms",
        "tokens_per_second",
        "decode_estimate",
        "input_tokens",
        "cached_input_tokens",
        "output_tokens",
        "reasoning_tokens",
        "cache_percent",
    ];
    let mut out = if json {
        String::from("[")
    } else {
        COLUMNS.join(",") + "\r\n"
    };
    for (i, r) in rows.iter().enumerate() {
        use serde_json::json;
        let fields = [
            json!(r.number),
            json!(r.task),
            json!(r.turn),
            json!(&*r.model),
            json!(r.ms.map(|ms| r.end - ms)),
            json!(r.end),
            json!(r.ms),
            json!(r.speed()),
            json!(r.decode),
            json!(r.input),
            json!(r.cached),
            json!(r.output),
            json!(r.reasoning),
            json!(r.hit()),
        ];
        if json {
            if i != 0 {
                out.push(',');
            }
            out.push('{');
            for (j, (k, v)) in COLUMNS.iter().zip(fields).enumerate() {
                if j != 0 {
                    out.push(',');
                }
                let _ = write!(out, "\"{k}\":{v}");
            }
            out.push('}');
        } else {
            for (j, v) in fields.iter().enumerate() {
                if j != 0 {
                    out.push(',');
                }
                if !v.is_null() {
                    let _ = write!(out, "{v}");
                }
            }
            out.push_str("\r\n");
        }
    }
    if json {
        out.push(']');
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    fn example() -> Panel {
        let mut d = Details::default();
        for n in 1..=28 {
            d.record(Request {
                number: n,
                task: n % 2,
                turn: Some(n / 5 + 1),
                end: 100000 + n as i64 * 1000,
                ms: (n != 25).then_some(1000),
                model: if n % 2 == 0 { "alpha" } else { "beta" }.into(),
                input: 300,
                output: n as i64,
                ..Default::default()
            });
        }
        Panel {
            data: Some(Arc::new(d)),
            snapshot: Some(Snapshot {
                samples: 28,
                ..Default::default()
            }),
            ..Default::default()
        }
    }
    fn click(p: &mut Panel, x: i32, y: i32) {
        let mut s = Scene::default();
        s.render(p, true);
        p.apply(s.pick(x, y).expect("missing hit target"));
    }
    #[test]
    fn clicking_overview_and_paging_preserve_the_selected_request_on_append() {
        let mut p = example();
        click(&mut p, 400, 427);
        assert!(p.tab == Tab::Requests);
        assert_eq!(p.selected, Some(28));
        click(&mut p, 436, 535);
        click(&mut p, 200, 453);
        assert_eq!(p.selected, Some(9));
        Arc::make_mut(p.data.as_mut().unwrap()).record(Request {
            number: 29,
            end: 150000,
            ..Default::default()
        });
        Scene::default().render(&mut p, false);
        assert_eq!((p.page, p.selected), (2, Some(9)));
        click(&mut p, 320, 535);
        assert_eq!((p.page, p.selected), (1, None));
    }
    #[test]
    fn sorting_filtering_and_drilling_into_a_task_use_the_displayed_subset() {
        let mut p = example();
        let data = p.data.clone().unwrap();
        click(&mut p, 145, 26);
        click(&mut p, 240, 120);
        assert_eq!(p.filtered(&data).last().unwrap().number, 25);
        click(&mut p, 240, 120);
        assert_eq!(p.filtered(&data)[0].number, 1);
        click(&mut p, 65, 80);
        assert!(p.filtered(&data).iter().all(|r| r.task == 0));
        click(&mut p, 230, 80);
        assert!(p.grouped);
        click(&mut p, 250, 26);
        click(&mut p, 52, 191);
        assert_eq!(p.task, Some(1));
        assert_eq!(p.filtered(&data).len(), 14);
        click(&mut p, 348, 80);
        assert_eq!(p.filtered(&data).len(), 28);
    }
    #[test]
    fn exports_have_matching_columns_and_preserve_unknown_values() {
        let p = example();
        let rows = p.filtered(p.data.as_ref().unwrap());
        let values: serde_json::Value = serde_json::from_str(&export(&rows, true)).unwrap();
        assert_eq!(values[0]["tokens_per_second"], 28.0);
        assert!(values[3]["start_ms"].is_null());
        assert!(values[3]["tokens_per_second"].is_null());
        let csv = export(&rows, false);
        assert_eq!(csv.lines().count(), 29);
        assert!(csv.lines().all(|l| l.split(',').count() == 14));
        assert!(!csv.contains("null"));
    }
}
