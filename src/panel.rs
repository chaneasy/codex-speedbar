//! One layout, hit map and selection model shared by both native renderers.
use crate::sampler::Sampler;
use speedbar::{
    Snapshot,
    requests::{Details, Request},
    view::{View, compact, count, duration, grouped, hit, time},
};
use std::{fmt::Write, sync::Arc};

mod layout;
use layout::Scene;
unsafe extern "C" {
    fn takePanelEvent(x: *mut i32, y: *mut i32, delta: *mut f64) -> i32;
    fn showPanel(items: *const layout::Item, count: i32, height: i32, scroll_step: i32);
    fn hidePanel();
    fn exportPanel(bytes: *const u8, length: i32, json: i32) -> i32;
}
#[derive(Default, Clone, Copy, PartialEq, Eq)]
pub enum Tab {
    #[default]
    Overview,
    History,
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
    Back,
    Task(usize),
    Sort(Sort),
    ToggleRange,
    Range(usize),
    Scroll(f64),
    Export(bool),
}
#[derive(Default)]
pub struct Panel {
    tab: Tab,
    sort: Sort,
    ascending: bool,
    range_open: bool,
    scroll: f64,
    selected: Option<usize>,
    task: Option<usize>,
    range: usize,
    revision: u64,
    data: Option<Arc<Details>>,
    dirty: bool,
    message: Option<bool>,
    scene: Scene,
}
impl Panel {
    pub fn close(&mut self) {
        if !self.scene.items.is_empty() {
            unsafe { hidePanel() };
            *self = Self::default();
        }
    }
    pub fn needs_details(&self) -> bool {
        matches!(self.tab, Tab::History | Tab::Requests | Tab::Tasks)
    }
    pub fn events(&mut self, sampler: &mut Sampler) {
        let inspecting = self.needs_details();
        let (mut x, mut y, mut delta) = (0, 0, 0.);
        let action = match unsafe { takePanelEvent(&mut x, &mut y, &mut delta) } {
            1 if self.tab == Tab::Overview => {
                self.dirty |= self.scene.hover(x, y);
                None
            }
            1 if matches!(self.tab, Tab::Requests | Tab::History) && self.selected.is_none() => {
                self.dirty |= self.scene.hover_data(x, y);
                None
            }
            2 => self.click(x, y),
            3 => Some(Action::Scroll(delta)),
            _ => None,
        };
        if let Some(a) = action {
            self.apply(a);
        }
        if !inspecting && self.needs_details() {
            sampler.request_details();
        } else if !self.needs_details() {
            sampler.details = None;
        }
    }
    fn click(&self, x: i32, y: i32) -> Option<Action> {
        let hit = self.scene.pick(x, y);
        // A click outside the open menu dismisses it without activating the
        // chart or export controls underneath. Tabs remain directly usable.
        if self.range_open && !matches!(hit, Some(Action::Range(_) | Action::Tab(_))) {
            return Some(Action::ToggleRange);
        }
        hit
    }
    fn apply(&mut self, a: Action) {
        if !matches!(a, Action::Scroll(_)) {
            self.dirty = true;
            self.message = None;
        }
        match a {
            Action::Tab(tab) => {
                self.reset();
                self.tab = tab;
            }
            Action::Back => self.selected = None,
            Action::Select(n) => {
                if self.tab != Tab::Requests {
                    self.reset();
                    self.tab = Tab::Requests;
                    if let Some(d) = &self.data {
                        self.scroll = Scene::offset_for_request(&self.filtered(d), n);
                    }
                }
                self.selected = Some(n);
            }
            Action::Task(i) => {
                self.reset();
                self.tab = Tab::Requests;
                self.task = Some(i);
            }
            Action::Scroll(delta) => {
                if self.scene.scroll_limit > 0 && self.selected.is_none() {
                    let next = (self.scroll + delta).clamp(0., f64::from(self.scene.scroll_limit));
                    self.dirty |= self.scroll.round() != next.round();
                    self.scroll = next;
                }
            }
            Action::ToggleRange => self.range_open = !self.range_open,
            Action::Range(i) => {
                self.range = i;
                self.range_open = false;
            }
            Action::Sort(s) => {
                self.ascending = self.sort == s && !self.ascending;
                self.sort = s;
                self.scroll = 0.;
            }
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
    }
    fn reset(&mut self) {
        self.task = None;
        self.range_open = false;
        self.scroll = 0.;
        self.selected = None;
        self.sort = Sort::Time;
        self.ascending = false;
    }
    fn filtered<'a>(&self, d: &'a Details) -> Vec<&'a Request> {
        let mut rows: Vec<_> = d
            .rows
            .iter()
            .rev()
            .filter(|r| self.task.is_none_or(|t| t == r.task))
            .collect();
        rows.sort_by(|a, b| {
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
    pub fn refresh(&mut self, sampler: &Sampler, view: &View, zh: bool, changed: bool) {
        if self.revision != sampler.revision || (self.data.is_some() && sampler.details.is_none()) {
            if self.needs_details() {
                self.reset();
            }
            self.message = None;
            self.revision = sampler.revision;
            self.dirty = true;
        }
        let same = match (&self.data, &sampler.details) {
            (Some(a), Some(b)) => Arc::ptr_eq(a, b),
            (None, None) => true,
            _ => false,
        };
        if changed || self.dirty || !same || self.scene.items.is_empty() {
            self.data = sampler.details.clone();
            self.draw(
                &sampler.snapshot.unwrap_or_else(Snapshot::unselected),
                view,
                zh,
            );
        }
    }
    fn draw(&mut self, snapshot: &Snapshot, view: &View, zh: bool) {
        self.dirty = false;
        let mut scene = std::mem::take(&mut self.scene);
        scene.render(self, snapshot, view, zh);
        unsafe {
            showPanel(
                scene.items.as_ptr(),
                scene.items.len() as i32,
                scene.height,
                scene.scroll_step,
            )
        };
        self.scene = scene;
    }
    #[cfg(target_os = "macos")]
    pub fn fixture(
        tab: Tab,
        data: Option<Details>,
        s: &Snapshot,
        view: &View,
        zh: bool,
        preview: crate::fixture::Preview,
    ) {
        let mut p = Self {
            tab,
            data: data.map(Arc::new),
            selected: preview.selected,
            task: preview.task,
            message: preview.message,
            range: preview.range,
            scroll: preview.scroll,
            range_open: preview.range_open,
            ..Self::default()
        };
        p.scene.help = preview.help;
        p.scene.hovered = preview.hovered;
        p.draw(s, view, zh);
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
            ..Default::default()
        }
    }
    fn scene(p: &mut Panel) -> Scene {
        let mut scene = Scene::default();
        let s = Snapshot {
            samples: 28,
            ..Default::default()
        };
        scene.render(p, &s, &View::new(&s, true), true);
        scene
    }
    fn click(p: &mut Panel, x: i32, y: i32) {
        p.scene = scene(p);
        let a = p.click(x, y).expect("missing hit target");
        p.apply(a);
    }
    #[test]
    fn overview_and_empty_states_do_not_need_request_history() {
        let mut p = Panel::default();
        assert!(!p.needs_details());
        let mut scene = scene(&mut p);
        assert_eq!(scene.height, 318);
        assert!(scene.pick(13, 100).is_none());
        for s in [
            Snapshot::unselected(),
            Snapshot::default(),
            Snapshot::unavailable(),
        ] {
            scene.render(&mut p, &s, &View::new(&s, true), true);
            assert_eq!(scene.height, 35);
            assert!(scene.pick(172, 15).is_none());
        }
    }
    #[test]
    fn history_and_scrolling_preserve_the_selected_request_on_append() {
        let mut p = example();
        click(&mut p, 88, 13);
        assert!(p.tab == Tab::History && p.needs_details());
        click(&mut p, 240, 47);
        assert!(p.range_open);
        assert_eq!(p.range, 0);
        click(&mut p, 223, 99);
        assert!(!p.range_open);
        assert_eq!(p.range, 1);
        click(&mut p, 261, 89);
        assert!(p.tab == Tab::Requests);
        assert_eq!(p.selected, Some(28));
        click(&mut p, 36, 46);
        p.scene = scene(&mut p);
        p.apply(Action::Scroll(180.));
        click(&mut p, 100, 232);
        assert_eq!(p.selected, Some(19));
        Arc::make_mut(p.data.as_mut().unwrap()).record(Request {
            number: 29,
            end: 150000,
            ..Default::default()
        });
        scene(&mut p);
        assert_eq!((p.scroll, p.selected), (180., Some(19)));
        click(&mut p, 36, 46);
        assert_eq!((p.scroll, p.selected), (180., None));
        p.scene = scene(&mut p);
        p.apply(Action::Scroll(-36.));
        assert_eq!(p.scroll, 144.);
    }
    #[test]
    fn scrolling_clips_partial_request_rows_and_keeps_the_same_offset_after_back() {
        let mut p = example();
        click(&mut p, 151, 13);
        p.scene = scene(&mut p);
        p.apply(Action::Scroll(11.25));
        p.apply(Action::Scroll(0.75));
        assert_eq!(p.scroll, 12.);
        p.scene = scene(&mut p);
        assert!(matches!(p.click(16, 57), Some(Action::Sort(Sort::Time))));
        assert!(matches!(p.click(16, 60), Some(Action::Select(28))));
        assert!(matches!(p.click(16, 86), Some(Action::Select(27))));
        assert!(matches!(p.click(16, 249), Some(Action::Select(23))));
        assert!(p.click(16, 250).is_none());
        click(&mut p, 16, 249);
        p.scene = scene(&mut p);
        assert_eq!(p.scene.scroll_step, 0);
        p.apply(Action::Scroll(-9.));
        click(&mut p, 36, 46);
        assert_eq!(p.scroll, 12.);
        p.scene = scene(&mut p);
        p.apply(Action::Scroll(9999.));
        assert_eq!(p.scroll, 23. * 38.);
        assert!(matches!(
            scene(&mut p).pick(16, 249),
            Some(Action::Select(1))
        ));
        click(&mut p, 102, 44);
        assert_eq!(p.scroll, 0.);
    }
    #[test]
    fn scrolling_tasks_hits_the_visible_source_and_stops_at_the_last_row() {
        let mut data = Details::default();
        for task in 0..9 {
            data.record(Request {
                task,
                number: task + 1,
                ..Request::default()
            });
        }
        let mut p = Panel {
            tab: Tab::Tasks,
            data: Some(Arc::new(data)),
            ..Panel::default()
        };
        p.scene = scene(&mut p);
        assert_eq!(p.scene.scroll_step, 64);
        p.apply(Action::Scroll(65.));
        p.scene = scene(&mut p);
        assert!(matches!(p.click(16, 62), Some(Action::Task(1))));
        assert!(matches!(p.click(16, 253), Some(Action::Task(4))));
        assert!(p.click(16, 254).is_none());
        p.apply(Action::Scroll(9999.));
        assert_eq!(p.scroll, 384.);
        click(&mut p, 16, 229);
        assert_eq!(p.task, Some(8));
        assert_eq!(p.scroll, 0.);
    }
    #[test]
    fn sorting_and_drilling_into_a_task_use_the_displayed_subset() {
        let mut p = example();
        let data = p.data.clone().unwrap();
        click(&mut p, 151, 13);
        click(&mut p, 105, 44);
        assert_eq!(p.filtered(&data).last().unwrap().number, 25);
        click(&mut p, 105, 44);
        assert_eq!(p.filtered(&data)[0].number, 1);
        click(&mut p, 208, 13);
        click(&mut p, 52, 144);
        assert_eq!(p.task, Some(1));
        assert_eq!(p.filtered(&data).len(), 14);
        click(&mut p, 151, 13);
        assert_eq!(p.filtered(&data).len(), 28);
    }
    #[test]
    fn range_menu_selects_one_option_and_consumes_outside_clicks() {
        let mut p = example();
        click(&mut p, 88, 13);
        click(&mut p, 220, 47);
        click(&mut p, 220, 123);
        assert_eq!(p.range, 2);
        assert!(!p.range_open);
        for (x, y) in [(51, 113), (23, 148), (227, 250), (220, 47)] {
            click(&mut p, 220, 47);
            assert!(p.range_open);
            click(&mut p, x, y);
            assert!(!p.range_open && p.tab == Tab::History);
            assert_eq!(p.range, 2);
        }
        click(&mut p, 220, 47);
        click(&mut p, 200, 75);
        assert_eq!(p.range, 0);
        click(&mut p, 220, 47);
        click(&mut p, 151, 13);
        assert!(!p.range_open && p.tab == Tab::Requests);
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
