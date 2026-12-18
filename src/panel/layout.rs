use super::*;

// Palette indexes match panel.h. For text, h is the font size and style
// encodes alignment (0 left, 1 right, 2 center) and semibold (4).
const INK: i32 = 0;
const MUTED: i32 = 1;
const GREEN: i32 = 2;
const STRIP: i32 = 3;
const RULE: i32 = 4;
const TINT: i32 = 5;
const WARN: i32 = 6;
#[repr(C)]
pub(super) struct Item {
    kind: i32,
    x: i32,
    y: i32,
    w: i32,
    h: i32,
    style: i32,
    ink: i32,
    text: [u8; 128],
}
#[derive(Default)]
pub(super) struct Scene {
    pub(super) items: Vec<Item>,
    hits: Vec<(usize, Action)>,
    zh: bool,
}
fn num(n: Option<i64>) -> String {
    n.map_or_else(|| "—".into(), |n| n.to_string())
}
fn speed(v: Option<f64>) -> String {
    v.map_or_else(|| "—".into(), |v| compact(v, false, false).into_owned())
}
fn model(r: &Request) -> &str {
    if r.model.is_empty() { "—" } else { &r.model }
}
impl Scene {
    pub(super) fn pick(&self, x: i32, y: i32) -> Option<Action> {
        self.hits.iter().rev().find_map(|&(i, a)| {
            let b = &self.items[i];
            (x >= b.x && x < b.x + b.w && y >= b.y && y < b.y + b.h).then_some(a)
        })
    }
    fn l(&self, cn: &'static str, en: &'static str) -> &'static str {
        if self.zh { cn } else { en }
    }
    fn task(&self, n: usize) -> String {
        if n == 0 {
            self.l("主会话", "Main").into()
        } else {
            format!("{} {n}", self.l("子任务", "Agent"))
        }
    }
    fn add(&mut self, kind: i32, rect: [i32; 4], style: i32, ink: i32, s: &str) {
        let [x, y, w, h] = rect;
        let mut text = [0; 128];
        let len = s.floor_char_boundary(127);
        text[..len].copy_from_slice(&s.as_bytes()[..len]);
        self.items.push(Item {
            kind,
            x,
            y,
            w,
            h,
            style,
            ink,
            text,
        });
    }
    fn text(&mut self, pos: [i32; 3], s: impl AsRef<str>, size: i32, style: i32, ink: i32) {
        let [x, y, w] = pos;
        self.add(0, [x, y, w, size], style, ink, s.as_ref());
    }
    fn rect(&mut self, rect: [i32; 4], r: i32, color: i32) {
        self.add(1, rect, r, color, "");
    }
    fn rule(&mut self, y: i32) {
        self.rect([22, y, 716, 1], 0, RULE);
    }
    fn hot(&mut self, rect: [i32; 4], action: Action) {
        self.hits.push((self.items.len(), action));
        self.add(4, rect, 0, 0, "");
    }
    fn button(&mut self, pos: [i32; 3], s: impl AsRef<str>, on: bool, a: Action) {
        let [x, y, w] = pos;
        let rect = [x, y - 13, w, 26];
        self.rect(rect, 6, if on { TINT } else { STRIP });
        self.text([x + 5, y, w - 10], s, 12, 6, if on { GREEN } else { INK });
        self.hot(rect, a);
    }
    pub(super) fn render(&mut self, p: &mut Panel, zh: bool) {
        self.zh = zh;
        self.items.clear();
        self.hits.clear();
        let s = p.snapshot.unwrap_or_default();
        for (i, (name, tab)) in [
            (self.l("概览", "Overview"), Tab::Overview),
            (self.l("请求列表", "Requests"), Tab::Requests),
            (self.l("子任务", "Agents"), Tab::Tasks),
        ]
        .into_iter()
        .enumerate()
        {
            let x = 22 + i as i32 * 96;
            let active = p.tab == tab;
            self.text([x, 26, 88], name, 14, 6, if active { GREEN } else { MUTED });
            self.hot([x, 4, 88, 46], Action::Tab(tab));
            if active {
                self.rect([x + 5, 48, 78, 3], 1, GREEN);
            }
        }
        self.rect([0, 51, 760, 1], 0, RULE);
        let status = if s.no_selection {
            self.l("请选择本地会话", "Select a local chat")
        } else if s.unavailable {
            self.l("数据暂不可用", "Data unavailable")
        } else if s.catching_up || p.data.is_none() {
            self.l("正在读取请求…", "Loading requests…")
        } else if s.partial {
            self.l("部分用量不可用", "Partial usage")
        } else if s.cache_unknown {
            self.l("部分缓存数据缺失", "Partial cache data")
        } else {
            self.l("当前会话", "Current session")
        };
        let status_ink = if s.partial || s.unavailable || s.cache_unknown {
            WARN
        } else if s.no_selection || p.data.is_none() {
            MUTED
        } else {
            GREEN
        };
        self.text([478, 26, 258], format!("●  {status}"), 12, 1, status_ink);
        let Some(data) = p.data.clone() else {
            self.text([40, 274, 680], status, 16, 6, MUTED);
            return;
        };
        let d = &*data;
        if d.rows.is_empty() {
            self.text(
                [40, 272, 680],
                self.l("等待第一条请求结算", "Waiting for the first request"),
                16,
                6,
                MUTED,
            );
            return;
        }
        p.pages = 1;
        let mut n = d.rows.len();
        match p.tab {
            Tab::Overview => self.overview(p, d, &s),
            Tab::Requests => n = self.requests(p, d),
            Tab::Tasks => self.tasks(p, d, &s),
        }
        self.rule(510);
        let msg = match p.message {
            Some(true) => self.l("导出完成", "Export saved").to_owned(),
            Some(false) => self
                .l("保存失败，请检查文件权限", "Unable to save file")
                .to_owned(),
            None => {
                if zh {
                    format!("共 {} 条请求  ·  可导出 {} 条", s.samples, n)
                } else {
                    format!("{} requests  ·  {} to export", s.samples, n)
                }
            }
        };
        self.text(
            [22, 535, 280],
            msg,
            12,
            0,
            if p.message == Some(false) {
                WARN
            } else {
                MUTED
            },
        );
        if p.pages > 1 {
            if p.page > 0 {
                self.button([305, 535, 38], "‹", false, Action::Prev);
            }
            self.text(
                [343, 535, 74],
                format!("{} / {}", p.page + 1, p.pages),
                12,
                6,
                INK,
            );
            if p.page + 1 < p.pages {
                self.button([417, 535, 38], "›", false, Action::Next);
            }
        }
        if n > 0 {
            self.text(
                [490, 535, 108],
                self.l("导出请求", "Export requests"),
                12,
                1,
                MUTED,
            );
            self.button([610, 535, 58], "CSV", false, Action::Export(false));
            self.button([675, 535, 63], "JSON", false, Action::Export(true));
        }
    }
    fn overview(&mut self, p: &Panel, d: &Details, s: &Snapshot) {
        let h = &s.history;
        let values = [
            (
                self.l("请求均速", "Request avg."),
                speed(h.requests.value()),
                "tok/s",
            ),
            (
                self.l("生成均速", "Decode avg."),
                h.decodes
                    .value()
                    .map_or_else(|| "—".into(), |v| format!("≈{}", speed(Some(v)))),
                "tok/s",
            ),
            (
                self.l("缓存命中率", "Cache hit"),
                hit(Some(s.cache_input), Some(s.cached)).into_owned(),
                "",
            ),
            (
                self.l("合计 Token", "Total tokens"),
                count(Some(s.input + s.output)).into_owned(),
                "",
            ),
        ];
        for (i, (label, v, unit)) in values.into_iter().enumerate() {
            let x = 24 + 184 * i as i32;
            if i > 0 {
                self.rect([x - 14, 71, 1, 45], 0, RULE);
            }
            self.text(
                [x, 76, 154],
                if unit.is_empty() {
                    label.to_owned()
                } else {
                    format!("{label}  ·  {unit}")
                },
                12,
                0,
                MUTED,
            );
            self.text([x, 104, 158], v, 23, 4, if i == 2 { GREEN } else { INK });
        }
        self.rule(134);
        self.text(
            [24, 159, 320],
            self.l("主会话请求速度  ·  tok/s", "Main request speed  ·  tok/s"),
            14,
            4,
            INK,
        );
        let range = [
            self.l("最近 10 分钟", "Last 10 min"),
            self.l("最近 30 分钟", "Last 30 min"),
            self.l("全部样本", "All samples"),
        ][p.range];
        self.button([600, 159, 136], format!("{range}  ↻"), false, Action::Range);
        let end = d.rows.back().map_or(0, |r| r.end);
        let cutoff = match p.range {
            0 => end - 600000,
            1 => end - 1800000,
            _ => i64::MIN,
        };
        let pts: Vec<_> = d
            .rows
            .iter()
            .filter(|r| r.task == 0 && r.end >= cutoff)
            .filter_map(|r| Some((r, r.speed()?)))
            .collect();
        if let (Some((first, _)), Some((last, _))) = (pts.first(), pts.last()) {
            let max = pts.iter().map(|p| p.1).fold(1., f64::max).ceil();
            for i in 0..3 {
                let y = 193 + 39 * i;
                self.text(
                    [20, y, 48],
                    if i == 2 {
                        "0".into()
                    } else {
                        speed(Some(max * (2 - i) as f64 / 2.))
                    },
                    11,
                    1,
                    MUTED,
                );
                self.rect([78, y, 651, 1], 0, RULE);
            }
            let span = (last.end - first.end).max(1);
            let mut prev = None;
            for (r, v) in &pts {
                let x = 728 - ((last.end - r.end) * 648 / span) as i32;
                let y = 271 - (v * 78. / max).round() as i32;
                if let Some((px, py)) = prev {
                    self.add(2, [px, py, x, y], 2, GREEN, "");
                }
                self.add(
                    3,
                    [x, y, if r.number == last.number { 4 } else { 2 }, 0],
                    0,
                    GREEN,
                    "",
                );
                self.hot([x - 5, y - 7, 11, 15], Action::Select(r.number));
                prev = Some((x, y));
            }
            if first.end != last.end {
                self.text([78, 286, 110], time(first.end), 11, 0, MUTED);
            }
            self.text([612, 286, 118], time(last.end), 11, 1, MUTED);
        } else {
            self.text(
                [26, 231, 708],
                self.l(
                    "此范围内没有有效的主会话计时",
                    "No timed main requests in this range",
                ),
                13,
                2,
                MUTED,
            );
        }
        let last = s.previous;
        self.rect([22, 306, 716, 44], 7, STRIP);
        self.text(
            [34, 328, 110],
            self.l("上一轮耗时", "Last turn"),
            12,
            4,
            INK,
        );
        if let Some(ms) = last
            .duration
            .filter(|&t| last.requests.ms > 0 && last.requests.ms <= t)
        {
            let w = (228. * last.requests.ms as f64 / ms as f64).round() as i32;
            self.rect([137, 324, 228, 8], 4, RULE);
            if w > 0 {
                self.rect([137, 324, w, 8], 4, GREEN);
            }
            self.text(
                [378, 328, 344],
                format!(
                    "{} {}    ·    {} {}",
                    self.l("请求", "Requests"),
                    seconds(Some(last.requests.ms)),
                    self.l("其余", "Other"),
                    seconds(Some(ms - last.requests.ms))
                ),
                12,
                1,
                INK,
            );
        } else {
            self.text([156, 328, 562], seconds(last.duration), 13, 1, MUTED);
        }
        self.text(
            [24, 377, 230],
            self.l("最近请求", "Recent requests"),
            14,
            4,
            INK,
        );
        self.text(
            [533, 377, 202],
            self.l("查看全部  →", "View all  →"),
            13,
            5,
            GREEN,
        );
        self.hot([544, 360, 194, 33], Action::Tab(Tab::Requests));
        let xs = [24, 132, 270, 417, 528, 628];
        for (i, t) in [
            self.l("结束时间", "Ended"),
            self.l("来源", "Source"),
            self.l("模型", "Model"),
            "tok/s",
            self.l("耗时", "Duration"),
            self.l("缓存命中", "Cache hit"),
        ]
        .iter()
        .enumerate()
        {
            self.text([xs[i], 402, 103], t, 11, if i >= 3 { 1 } else { 0 }, MUTED);
        }
        for (i, r) in d.rows.iter().rev().take(3).enumerate() {
            let y = 427 + i as i32 * 30;
            self.rule(y - 15);
            self.hot([22, y - 14, 716, 29], Action::Select(r.number));
            for (j, t) in [
                time(r.end),
                self.task(r.task),
                model(r).into(),
                speed(r.speed()),
                seconds(r.ms).into_owned(),
                hit(Some(r.input), r.cached).into_owned(),
            ]
            .iter()
            .enumerate()
            {
                self.text(
                    [xs[j], y, if j == 2 { 142 } else { 103 }],
                    t,
                    13,
                    if j >= 3 { 1 } else { 0 },
                    if j == 3 { GREEN } else { INK },
                );
            }
        }
    }
    fn requests(&mut self, p: &mut Panel, d: &Details) -> usize {
        let rows = p.filtered(d);
        p.pages = rows.len().div_ceil(PAGE).max(1);
        if let Some(i) = rows.iter().position(|r| Some(r.number) == p.selected) {
            p.page = i / PAGE;
        }
        p.page = p.page.min(p.pages - 1);
        let label = match p.model.as_deref() {
            Some("") => self.l("未知模型", "Unknown"),
            Some(s) => s,
            None => self.l("全部模型", "All models"),
        };
        self.button(
            [22, 80, 166],
            format!("{label}  ↻"),
            p.model.is_some(),
            Action::Model,
        );
        self.button(
            [196, 80, 115],
            self.l("按轮次分组", "Group turns"),
            p.grouped,
            Action::Group,
        );
        self.button([319, 80, 76], self.l("重置", "Reset"), false, Action::Reset);
        self.text(
            [408, 80, 323],
            p.task.map_or_else(
                || {
                    if self.zh {
                        format!("最近 {} 条请求", d.rows.len())
                    } else {
                        format!("Latest {} requests", d.rows.len())
                    }
                },
                |i| self.task(i),
            ),
            12,
            1,
            MUTED,
        );
        if rows.is_empty() {
            self.text(
                [22, 270, 716],
                self.l(
                    "最近 100 条请求中没有匹配项，点击重置查看全部",
                    "No matches in the latest 100 requests. Reset to see all.",
                ),
                14,
                2,
                MUTED,
            );
            return 0;
        }
        let mut speeds: Vec<_> = rows.iter().filter_map(|r| r.speed()).collect();
        speeds.sort_by(f64::total_cmp);
        let slow = if speeds.len() >= 5 {
            (speeds[(speeds.len() - 1) / 2] + speeds[speeds.len() / 2]) * 0.25
        } else {
            0.
        };
        let xs = [30, 114, 212, 300, 385];
        let widths = [80, 97, 80, 76, 82];
        self.rect([22, 107, 455, 30], 5, STRIP);
        let headers = [
            (self.l("时间", "Time"), Some(Sort::Time)),
            (
                if p.grouped {
                    self.l("来源 / 轮", "Task / turn")
                } else {
                    self.l("模型", "Model")
                },
                None,
            ),
            ("tok/s", Some(Sort::Speed)),
            (self.l("耗时", "Duration"), Some(Sort::Duration)),
            ("Token", Some(Sort::Tokens)),
        ];
        for (i, (title, sort)) in headers.into_iter().enumerate() {
            let active = sort == Some(p.sort);
            let suffix = if !active {
                ""
            } else if p.ascending {
                " ↑"
            } else {
                " ↓"
            };
            self.text(
                [xs[i], 122, widths[i]],
                format!("{title}{suffix}"),
                12,
                if i > 1 { 5 } else { 4 },
                if active { GREEN } else { MUTED },
            );
            if let Some(k) = sort {
                self.hot([xs[i], 107, widths[i], 30], Action::Sort(k));
            }
        }
        let selected = rows
            .iter()
            .find(|r| Some(r.number) == p.selected)
            .copied()
            .unwrap_or(rows[p.page * PAGE]);
        let mut any_slow = false;
        for (i, r) in rows.iter().skip(p.page * PAGE).take(PAGE).enumerate() {
            let y = 156 + 33 * i as i32;
            let active = r.number == selected.number;
            let is_slow = r.speed().is_some_and(|v| v < slow);
            any_slow |= is_slow;
            if active {
                self.rect([22, y - 16, 455, 32], 5, TINT);
                self.rect([22, y - 9, 3, 18], 1, GREEN);
            }
            if p.grouped && i > 0 {
                let prev = rows[p.page * PAGE + i - 1];
                if (prev.task, prev.turn) != (r.task, r.turn) {
                    self.rect([22, y - 17, 455, 1], 0, RULE);
                }
            }
            self.hot([22, y - 16, 455, 32], Action::Select(r.number));
            let second = if p.grouped {
                format!(
                    "{} / {}",
                    self.task(r.task),
                    r.turn.map_or_else(|| "—".into(), |v| v.to_string())
                )
            } else {
                model(r).to_owned()
            };
            for (j, t) in [
                time(r.end),
                second,
                speed(r.speed()),
                seconds(r.ms).into_owned(),
                count(Some(r.tokens())).into_owned(),
            ]
            .iter()
            .enumerate()
            {
                self.text(
                    [xs[j], y, widths[j]],
                    t,
                    12,
                    if j < 2 { 0 } else { 1 },
                    if j == 2 && is_slow {
                        WARN
                    } else if active {
                        GREEN
                    } else {
                        INK
                    },
                );
            }
        }
        if any_slow {
            self.text(
                [25, 489, 450],
                self.l(
                    "橙色速度低于当前结果中位数的一半",
                    "Amber marks speeds below half the filtered median",
                ),
                11,
                0,
                WARN,
            );
        }
        self.request_detail(selected);
        rows.len()
    }
    fn request_detail(&mut self, r: &Request) {
        self.rect([495, 107, 243, 391], 9, STRIP);
        self.text(
            [510, 130, 204],
            format!("{} #{}", self.l("请求", "Request"), r.number),
            15,
            4,
            INK,
        );
        let source = format!(
            "{}  ·  {} {}",
            self.task(r.task),
            self.l("轮次", "Turn"),
            r.turn.map_or_else(|| "—".into(), |v| v.to_string())
        );
        self.text([510, 153, 214], source, 12, 0, GREEN);
        self.text([510, 174, 214], model(r), 12, 0, MUTED);
        let fields = [
            (
                self.l("开始", "Start"),
                r.ms.map_or_else(|| "—".into(), |ms| time(r.end - ms)),
            ),
            (self.l("结束", "End"), time(r.end)),
            (
                self.l("请求速度", "Request"),
                r.speed()
                    .map_or_else(|| "—".into(), |v| compact(v, false, true).into_owned()),
            ),
            (
                self.l("生成速度", "Decode"),
                r.decode
                    .map_or_else(|| "—".into(), |v| compact(v, true, true).into_owned()),
            ),
            (self.l("请求耗时", "Duration"), seconds(r.ms).into_owned()),
            (self.l("输入", "Input"), r.input.to_string()),
            (self.l("缓存输入", "Cached"), num(r.cached)),
            (
                self.l("未缓存输入", "Uncached"),
                num(r.cached.map(|c| r.input - c)),
            ),
            (self.l("输出", "Output"), r.output.to_string()),
            (self.l("其中推理", "Reasoning"), num(r.reasoning)),
            (self.l("合计 Token", "Total tokens"), r.tokens().to_string()),
            (
                self.l("缓存命中率", "Cache hit"),
                hit(Some(r.input), r.cached).into_owned(),
            ),
        ];
        for (i, (k, v)) in fields.into_iter().enumerate() {
            let y = 199 + 23 * i as i32 + if i >= 5 { 9 } else { 0 };
            self.text([510, y, 108], k, 12, 0, MUTED);
            self.text([619, y, 104], v, 12, 5, if i == 11 { GREEN } else { INK });
        }
        self.rect([510, 303, 213, 1], 0, RULE);
        if let Some(p) = r.hit() {
            self.rect([510, 479, 213, 5], 2, RULE);
            self.rect([510, 479, (2.13 * p).round() as i32, 5], 2, GREEN);
        }
    }
    fn tasks(&mut self, p: &mut Panel, d: &Details, s: &Snapshot) {
        let tasks: Vec<_> = d
            .tasks
            .iter()
            .enumerate()
            .filter(|(_, t)| t.samples > 0)
            .collect();
        p.pages = tasks.len().div_ceil(PAGE).max(1);
        p.page = p.page.min(p.pages - 1);
        self.text(
            [24, 81, 700],
            self.l(
                "当前会话累计  ·  选择来源查看最近请求",
                "Session totals  ·  Select a source to inspect recent requests",
            ),
            13,
            4,
            MUTED,
        );
        let xs = [32, 156, 244, 342, 440, 550];
        let widths = [120, 75, 86, 86, 92, 176];
        self.rect([22, 108, 716, 30], 5, STRIP);
        for (i, t) in [
            self.l("来源", "Source"),
            self.l("请求数", "Requests"),
            self.l("输入", "Input"),
            self.l("输出", "Output"),
            self.l("缓存命中", "Cache hit"),
            self.l("Token 占比", "Token share"),
        ]
        .iter()
        .enumerate()
        {
            self.text(
                [xs[i], 123, widths[i]],
                t,
                12,
                if i == 0 { 4 } else { 5 },
                MUTED,
            );
        }
        for (i, (task, t)) in tasks.iter().skip(p.page * PAGE).take(PAGE).enumerate() {
            let y = 157 + i as i32 * 34;
            let total = s.input + s.output;
            let share = if total > 0 {
                (t.input + t.output) as f64 / total as f64
            } else {
                0.
            };
            self.hot([22, y - 16, 716, 33], Action::Task(*task));
            self.rect([550, y - 3, 110, 7], 3, STRIP);
            self.rect([550, y - 3, (share * 110.).round() as i32, 7], 3, GREEN);
            let cache = hit(Some(t.cache_input), Some(t.cached));
            for (j, v) in [
                self.task(*task),
                t.samples.to_string(),
                count(Some(t.input)).into_owned(),
                count(Some(t.output)).into_owned(),
                format!("{cache}{}", if t.partial { "*" } else { "" }),
                if total > 0 {
                    format!("{:.1}%", share * 100.)
                } else {
                    "—".into()
                },
            ]
            .iter()
            .enumerate()
            {
                self.text(
                    [xs[j], y, widths[j]],
                    v,
                    13,
                    if j == 0 { 4 } else { 1 },
                    if j == 0 { GREEN } else { INK },
                );
            }
            self.rule(y + 17);
        }
        if d.tasks.iter().any(|t| t.partial) {
            self.text(
                [24, 494, 700],
                self.l(
                    "* 仅统计缓存数据完整的请求",
                    "* Only requests with known cache counts are included",
                ),
                11,
                0,
                MUTED,
            );
        }
    }
}
