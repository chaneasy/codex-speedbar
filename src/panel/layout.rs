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
const SURFACE: i32 = 7;
const MONO: i32 = 8;
// Center a measurement as one line, with a lighter unit after the space.
const MEASUREMENT: i32 = 16;
// Validated model slugs are ASCII, at most 64 characters. Fixed-width type
// gives even the widest names room in at most two lines on either platform.
const MODEL_COLUMNS: usize = 36;
const INFO_RADIUS: i32 = 6;
const INFO_GAP: i32 = 4;
unsafe extern "C" {
    fn metricLabelWidth(label: *const Item) -> i32;
}
const ROW_TOP: i32 = 69;
const ROW_HEIGHT: i32 = 21;

// The native renderer fits the bubble to the actual font on each display.
const TOOLTIP: i32 = 5;
const HELP: [(&str, &str); 6] = [
    ("输出÷总耗时\n含工具用时", "Output / full\nturn duration"),
    ("输出÷请求耗时\n含首字等待", "Output / total\nrequest time"),
    ("上轮取末次\n会话取均值", "Last request /\nsession mean"),
    ("从提问到首字", "Initial wait"),
    ("不含轮间空闲", "Excludes gaps\nbetween turns"),
    ("缓存输入占比", "Cached share\nof input"),
];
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
    pub(super) height: i32,
    pub(super) help: Option<usize>,
    info_centers: [i32; HELP.len()],
}
fn num(n: Option<i64>) -> String {
    n.map_or_else(|| "—".into(), grouped)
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
    fn duration_label(&self, ms: Option<i64>) -> String {
        let text = duration(ms);
        if self.zh
            && let Some(number) = text.strip_suffix(" s")
        {
            return format!("{number} 秒");
        }
        text.into_owned()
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
        self.rect([10, y, 260, 1], 0, RULE);
    }
    fn hot(&mut self, rect: [i32; 4], action: Action) {
        self.hits.push((self.items.len(), action));
        self.add(4, rect, 0, 0, "");
    }
    fn button(&mut self, pos: [i32; 3], s: impl AsRef<str>, a: Action) {
        let [x, y, w] = pos;
        let rect = [x, y - 10, w, 20];
        self.rect(rect, 6, STRIP);
        self.text([x + 3, y, w - 6], s, 10, 6, INK);
        self.hot(rect, a);
    }
    pub(super) fn render(&mut self, p: &mut Panel, s: &Snapshot, view: &View, zh: bool) {
        self.zh = zh;
        self.items.clear();
        self.hits.clear();
        self.height = 266;
        if p.tab != Tab::Overview {
            self.help = None;
        }
        p.pages = 1;
        if s.no_selection
            || s.unavailable
            || s.catching_up
            || (s.samples == 0 && s.previous.at == 0)
        {
            self.height = 30;
            self.help = None;
            self.text(
                [12, 15, 256],
                &view.fields[3],
                11,
                0,
                if view.warning { WARN } else { MUTED },
            );
            return;
        }
        self.rule(29);
        for (i, (name, tab)) in [
            (self.l("概览", "Overview"), Tab::Overview),
            (self.l("历史", "History"), Tab::History),
            (self.l("请求", "Requests"), Tab::Requests),
            (self.l("子任务", "Agents"), Tab::Tasks),
        ]
        .into_iter()
        .enumerate()
        {
            let x = 10 + i as i32 * 65;
            let active = p.tab == tab;
            self.text(
                [x, 15, 65],
                name,
                11,
                if active { 6 } else { 2 },
                if active { GREEN } else { MUTED },
            );
            self.hot([x, 1, 65, 28], Action::Tab(tab));
            if active {
                self.rect([x + 9, 28, 47, 2], 1, GREEN);
            }
        }
        if p.tab == Tab::Overview {
            self.overview(s, view);
            return;
        }
        let Some(d) = p.data.clone() else {
            self.text(
                [12, 140, 256],
                self.l("正在读取请求…", "Loading requests…"),
                11,
                2,
                MUTED,
            );
            return;
        };
        if d.rows.is_empty() {
            self.text(
                [12, 140, 256],
                self.l("暂无已完成请求", "No settled requests"),
                11,
                2,
                MUTED,
            );
            return;
        }
        let mut n = d.rows.len();
        match p.tab {
            Tab::History => self.history(p, &d, s, view),
            Tab::Requests => n = self.requests(p, &d),
            Tab::Tasks => self.tasks(p, &d, s),
            Tab::Overview => unreachable!(),
        }
        self.rule(234);
        if p.pages > 1 && p.selected.is_none() {
            if p.page > 0 {
                self.button([10, 250, 24], "‹", Action::Prev);
            }
            self.text(
                [34, 250, 45],
                format!("{} / {}", p.page + 1, p.pages),
                10,
                2,
                INK,
            );
            if p.page + 1 < p.pages {
                self.button([79, 250, 24], "›", Action::Next);
            }
        }
        let msg = match p.message {
            Some(true) => self.l("已保存", "Saved").into(),
            Some(false) => self.l("保存失败", "Failed").into(),
            None if let Some(task) = p.task => format!("{} · {n}", self.task(task)),
            None => format!("{n} {}", self.l("条", "rows")),
        };
        self.text(
            [106, 250, 64],
            msg,
            10,
            1,
            if p.message == Some(false) {
                WARN
            } else {
                MUTED
            },
        );
        if n > 0 {
            self.button([177, 250, 42], "CSV", Action::Export(false));
            self.button([224, 250, 46], "JSON", Action::Export(true));
        }
    }
    pub(super) fn hover(&mut self, x: i32, y: i32) -> bool {
        let row = (y - ROW_TOP).div_euclid(ROW_HEIGHT);
        let hovered = (self.height > ROW_TOP
            && (0..HELP.len() as i32).contains(&row)
            && (x - self.info_centers[row as usize]).abs() < 9
            && (y - ROW_TOP - row * ROW_HEIGHT - 11).abs() < 10)
            .then_some(row as usize);
        let changed = hovered != self.help;
        self.help = hovered;
        changed
    }
    fn info_icon(&mut self, row: usize, active: bool) {
        let label = self.items.last().expect("info icon follows its label");
        // SAFETY: The renderer reads this NUL-terminated label synchronously, before
        // appending the icon can reallocate the command buffer.
        let width = unsafe { metricLabelWidth(label) }.min(label.w);
        let x = label.x + width + INFO_GAP + INFO_RADIUS;
        let y = label.y;
        self.info_centers[row] = x;
        let (rim, fill, mark) = if active {
            (GREEN, GREEN, SURFACE)
        } else {
            (MUTED, SURFACE, MUTED)
        };
        self.add(3, [x, y, INFO_RADIUS, 0], 0, rim, "");
        self.add(3, [x, y, INFO_RADIUS - 1, 0], 0, fill, "");
        self.add(3, [x, y - 2, 1, 0], 0, mark, "");
        self.add(2, [x, y, x, y + 3], 1, mark, "");
    }
    fn overview(&mut self, s: &Snapshot, v: &View) {
        let f = &v.fields;
        self.text([16, 52, 84], self.l("指标", "Metric"), 11, 4, INK);
        self.text([108, 44, 74], &f[5], 11, 6, INK);
        self.text([187, 44, 79], self.l("当前会话", "Session"), 11, 6, INK);
        let ended = if s.previous.at > 0 {
            f[6].trim_end_matches(" 完成")
        } else {
            "—"
        };
        self.text([108, 59, 74], ended, 10, 2, MUTED);
        let turns = match (self.zh, s.history.completed) {
            (true, _) => f[29].to_string(),
            (false, 1) => "1 turn".into(),
            (false, n) => format!("{} turns", grouped(n)),
        };
        self.text([187, 59, 79], turns, 10, 2, MUTED);
        let rows = [
            (self.l("问答均速", "Turn avg."), 8, 27),
            (self.l("请求均速", "Request avg."), 12, 31),
            (self.l("生成速度", "Decode"), 14, 33),
            (self.l("首字延迟", "First token"), 16, 35),
            (self.l("耗时", "Duration"), 18, 37),
            (self.l("缓存命中", "Cache hit"), 20, 39),
            (self.l("输入", "Input"), 21, 40),
            (self.l("输出", "Output"), 22, 41),
            (self.l("合计", "Total"), 23, 42),
        ];
        // The final row ends at 258, leaving an 8-point inset at the bottom.
        self.rect([10, 237, 260, 21], 4, STRIP);
        for x in [105, 185] {
            self.rect([x, 37, 1, 221], 0, RULE);
        }
        for (i, (label, prev, total)) in rows.into_iter().enumerate() {
            let top = ROW_TOP + ROW_HEIGHT * i as i32;
            self.rule(top);
            let y = top + 11;
            let active = i < HELP.len() && self.help == Some(i);
            self.text(
                [16, y, 68],
                label,
                11,
                if i == 8 { 4 } else { 0 },
                if active {
                    GREEN
                } else if i == 8 {
                    INK
                } else {
                    MUTED
                },
            );
            if i < HELP.len() {
                self.info_icon(i, active);
            }
            for (x, w, k, partial) in [
                (109, 72, prev, s.previous.partial_cache),
                (189, 76, total, s.cache_unknown),
            ] {
                let raw = f[k].as_ref();
                let value: std::borrow::Cow<'_, str> = match i {
                    _ if raw == "—" => raw.into(),
                    3 | 4 if self.zh => format!("{} 秒", raw.trim_end_matches(" s")).into(),
                    5 if partial => format!("{raw}*").into(),
                    _ => raw.into(),
                };
                self.text(
                    [x, y, w],
                    value,
                    if i < 2 { 12 } else { 11 },
                    MEASUREMENT | if i < 2 || i == 8 { 6 } else { 2 },
                    INK,
                );
            }
        }
        if let Some(row) = self.help
            && let Some(&(cn, en)) = HELP.get(row)
        {
            let copy = self.l(cn, en);
            let top = ROW_TOP + row as i32 * ROW_HEIGHT;
            // Clear only the labels behind the bubble to avoid showing half a glyph.
            // Leave the value columns and the hovered label untouched.
            let first = if row == 0 {
                31
            } else {
                top - ROW_HEIGHT * row.min(copy.lines().count()) as i32 + 1
            };
            self.rect([10, first, 95, top - first], 0, SURFACE);
            let icon_y = top + 11;
            self.add(
                TOOLTIP,
                [self.info_centers[row], icon_y - INFO_RADIUS - 2, 82, 10],
                4,
                INK,
                copy,
            );
        }
    }
    fn range_selector(&mut self, p: &Panel) {
        let options = [
            self.l("10 分钟", "10 min"),
            self.l("30 分钟", "30 min"),
            self.l("全部", "All"),
        ];
        let ink = if p.range_open { GREEN } else { INK };
        self.rect(
            [188, 36, 82, 22],
            5,
            if p.range_open { TINT } else { STRIP },
        );
        self.text([191, 47, 56], options[p.range], 11, 6, ink);
        let (edge, mid) = if p.range_open { (49, 45) } else { (45, 49) };
        self.add(2, [251, edge, 255, mid], 1, ink, "");
        self.add(2, [255, mid, 259, edge], 1, ink, "");
        self.hot([188, 36, 82, 22], Action::ToggleRange);
        if !p.range_open {
            return;
        }
        self.rect([177, 60, 94, 78], 7, RULE);
        self.rect([178, 61, 92, 76], 6, SURFACE);
        for (i, label) in options.into_iter().enumerate() {
            let y = 75 + i as i32 * 24;
            let active = p.range == i;
            let ink = if active { GREEN } else { MUTED };
            let bg = if active { TINT } else { SURFACE };
            self.rect([181, y - 11, 86, 22], 4, bg);
            self.add(3, [193, y, 5, 0], 0, ink, "");
            self.add(3, [193, y, 4, 0], 0, bg, "");
            if active {
                self.add(3, [193, y, 2, 0], 0, GREEN, "");
            }
            self.text(
                [206, y, 58],
                label,
                11,
                if active { 4 } else { 0 },
                if active { GREEN } else { INK },
            );
            self.hot([178, y - 12, 92, 24], Action::Range(i));
        }
    }
    fn history(&mut self, p: &Panel, d: &Details, s: &Snapshot, v: &View) {
        self.text(
            [12, 47, 168],
            self.l("主会话请求 · tok/s", "Main requests · tok/s"),
            11,
            4,
            INK,
        );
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
            let span = (last.end - first.end).max(1);
            for i in 0..=2 {
                let y = 68 + i * 24;
                self.text(
                    [10, y, 33],
                    if i == 2 {
                        "0".into()
                    } else {
                        speed(Some(max * (2 - i) as f64 / 2.))
                    },
                    10,
                    1,
                    MUTED,
                );
                self.rect([49, y, 217, 1], 0, RULE);
            }
            let mut prev = None;
            for (r, val) in &pts {
                let x = 265 - ((last.end - r.end) * 214 / span) as i32;
                let y = 116 - (val * 48. / max).round() as i32;
                if let Some((px, py)) = prev {
                    self.add(2, [px, py, x, y], 1, GREEN, "");
                }
                self.add(
                    3,
                    [x, y, if r.number == last.number { 3 } else { 2 }, 0],
                    0,
                    GREEN,
                    "",
                );
                self.hot([x - 4, y - 6, 9, 13], Action::Select(r.number));
                prev = Some((x, y));
            }
            if first.end != last.end {
                self.text([49, 127, 80], time(first.end), 10, 0, MUTED);
            }
            self.text([187, 127, 80], time(last.end), 10, 1, MUTED);
        } else {
            self.text(
                [10, 94, 260],
                self.l("此范围内暂无有效计时", "No timed requests in range"),
                11,
                2,
                MUTED,
            );
        }
        self.rule(139);
        let prev = s.previous;
        let ms = prev
            .duration
            .filter(|&t| prev.requests.ms > 0 && prev.requests.ms <= t);
        let h = s.history;
        for (i, (k, val)) in [
            (
                self.l("上一轮末次请求", "Last turn · final request"),
                v.fields[10].to_string(),
            ),
            (
                self.l("上一轮请求耗时", "Timed requests"),
                self.duration_label(ms.map(|_| prev.requests.ms)),
            ),
            (
                self.l("上一轮其余耗时", "Other time"),
                self.duration_label(ms.map(|t| t - prev.requests.ms)),
            ),
            (
                self.l("会话生成样本 / 有效请求", "Decode / timed requests"),
                format!(
                    "{} / {}",
                    grouped(h.decodes.samples),
                    grouped(h.requests.samples)
                ),
            ),
            (
                self.l("会话请求总数", "Session requests"),
                grouped(s.samples),
            ),
        ]
        .into_iter()
        .enumerate()
        {
            let y = 151 + i as i32 * 18;
            self.text([12, y, 158], k, 11, 0, MUTED);
            self.text([173, y, 95], val, 11, 1, INK);
        }
        self.range_selector(p);
    }
    fn model_label(&mut self, r: &Request, y: i32, ink: i32) {
        let label = model(r);
        let (first, rest) = label.split_at(label.floor_char_boundary(MODEL_COLUMNS));
        self.text([14, y, 252], first, 10, MONO, ink);
        if !rest.is_empty() {
            self.text([14, y + 12, 252], rest, 10, MONO, ink);
        }
    }
    fn requests(&mut self, p: &mut Panel, d: &Details) -> usize {
        let rows = p.filtered(d);
        let multiline = rows.iter().any(|r| r.model.len() > MODEL_COLUMNS);
        let (per_page, stride) = if multiline { (4, 45) } else { (5, 36) };
        p.pages = rows.len().div_ceil(per_page).max(1);
        if let Some(i) = rows.iter().position(|r| Some(r.number) == p.selected) {
            p.page = i / per_page;
            self.request_detail(rows[i]);
            return rows.len();
        }
        p.selected = None;
        p.page = p.page.min(p.pages - 1);
        if rows.is_empty() {
            self.text(
                [10, 125, 260],
                self.l("此来源暂无最近请求", "No recent requests for this source"),
                11,
                2,
                MUTED,
            );
            self.button(
                [90, 155, 100],
                self.l("全部请求", "All requests"),
                Action::Tab(Tab::Requests),
            );
            return 0;
        }
        let mut speeds: Vec<_> = rows.iter().filter_map(|r| r.speed()).collect();
        speeds.sort_by(f64::total_cmp);
        let threshold = if speeds.len() >= 5 {
            (speeds[(speeds.len() - 1) / 2] + speeds[speeds.len() / 2]) * 0.25
        } else {
            0.
        };
        let cols = [(14, 60), (77, 56), (137, 59), (200, 66)];
        self.rect([10, 34, 260, 20], 4, STRIP);
        for (i, (title, sort)) in [
            (self.l("时间", "Time"), Sort::Time),
            ("tok/s", Sort::Speed),
            (self.l("耗时 (秒)", "Sec."), Sort::Duration),
            ("Token", Sort::Tokens),
        ]
        .into_iter()
        .enumerate()
        {
            let active = sort == p.sort;
            let suffix = if !active {
                ""
            } else if p.ascending {
                " ↑"
            } else {
                " ↓"
            };
            let (x, w) = cols[i];
            self.text(
                [x, 44, w],
                format!("{title}{suffix}"),
                10,
                if i == 0 { 4 } else { 5 },
                if active { GREEN } else { MUTED },
            );
            self.hot([x, 34, w, 20], Action::Sort(sort));
        }
        for (i, r) in rows
            .iter()
            .skip(p.page * per_page)
            .take(per_page)
            .enumerate()
        {
            let top = 54 + i as i32 * stride;
            if i > 0 {
                self.rule(top);
            }
            self.hot([10, top, 260, stride], Action::Select(r.number));
            let slow = r.speed().is_some_and(|v| v < threshold);
            for (j, t) in [
                time(r.end),
                speed(r.speed()),
                duration(r.ms).trim_end_matches(" s").into(),
                count(Some(r.tokens())).into_owned(),
            ]
            .into_iter()
            .enumerate()
            {
                let (x, w) = cols[j];
                let ink = if j == 1 && slow {
                    WARN
                } else if j == 0 {
                    GREEN
                } else {
                    INK
                };
                self.text([x, top + 11, w], t, 11, i32::from(j > 0), ink);
            }
            self.model_label(r, top + 26, MUTED);
        }
        rows.len()
    }
    fn request_detail(&mut self, r: &Request) {
        self.button([10, 46, 58], self.l("‹ 返回", "‹ Back"), Action::Back);
        self.text(
            [72, 46, 196],
            format!(
                "#{}  ·  {}  ·  {} {}",
                r.number,
                self.task(r.task),
                self.l("轮次", "Turn"),
                r.turn.map_or_else(|| "—".into(), |v| v.to_string())
            ),
            11,
            5,
            INK,
        );
        let wrapped = r.model.len() > MODEL_COLUMNS;
        self.model_label(r, 65, GREEN);
        self.rule(if wrapped { 87 } else { 78 });
        let fields = [
            (
                self.l("开始", "Start"),
                r.ms.map_or_else(|| "—".into(), |ms| time(r.end - ms)),
            ),
            (self.l("结束", "End"), time(r.end)),
            (
                self.l("请求", "Request"),
                r.speed()
                    .map_or_else(|| "—".into(), |v| compact(v, false, true).into_owned()),
            ),
            (
                self.l("生成", "Decode"),
                r.decode
                    .map_or_else(|| "—".into(), |v| compact(v, true, true).into_owned()),
            ),
            (self.l("耗时", "Duration"), self.duration_label(r.ms)),
            (
                self.l("命中", "Cache hit"),
                hit(Some(r.input), r.cached).into_owned(),
            ),
            (self.l("输入", "Input"), grouped(r.input)),
            (self.l("输出", "Output"), grouped(r.output)),
            (self.l("已缓存", "Cached"), num(r.cached)),
            (
                self.l("未缓存", "Uncached"),
                num(r.cached.map(|c| r.input - c)),
            ),
            (self.l("推理", "Reasoning"), num(r.reasoning)),
            (self.l("合计", "Total"), grouped(r.tokens())),
        ];
        self.rule(if wrapped { 161 } else { 156 });
        for (i, (k, val)) in fields.into_iter().enumerate() {
            let x = 12 + (i % 2) as i32 * 134;
            let (first, step) = if wrapped { (101, 22) } else { (92, 24) };
            let y = first + (i / 2) as i32 * step + if i >= 6 { 7 } else { 0 };
            self.text([x, y, 51], k, 10, 0, MUTED);
            self.text([x + 52, y, 70], val, 11, 1, INK);
        }
    }
    fn tasks(&mut self, p: &mut Panel, d: &Details, s: &Snapshot) {
        let tasks: Vec<_> = d
            .tasks
            .iter()
            .enumerate()
            .filter(|(_, t)| t.samples > 0)
            .collect();
        const SOURCES: usize = 4;
        p.pages = tasks.len().div_ceil(SOURCES).max(1);
        p.page = p.page.min(p.pages - 1);
        self.text(
            [12, 45, 180],
            self.l("来源与请求数", "Source and requests"),
            10,
            0,
            MUTED,
        );
        self.text(
            [194, 45, 74],
            self.l("Token 占比", "Token share"),
            10,
            1,
            MUTED,
        );
        let total = s.input + s.output;
        for (i, (task, t)) in tasks
            .iter()
            .skip(p.page * SOURCES)
            .take(SOURCES)
            .enumerate()
        {
            let y = 67 + i as i32 * 44;
            if i > 0 {
                self.rule(y - 13);
            }
            self.hot([10, y - 12, 260, 43], Action::Task(*task));
            self.text([12, y, 65], self.task(*task), 11, 4, GREEN);
            self.text([80, y, 45], grouped(t.samples), 11, 1, INK);
            let share = if total > 0 {
                (t.input + t.output) as f64 / total as f64
            } else {
                0.
            };
            self.rect([137, y - 2, 79, 4], 2, STRIP);
            if share > 0. {
                self.rect(
                    [137, y - 2, (share * 79.).round().max(1.) as i32, 4],
                    2,
                    GREEN,
                );
            }
            self.text(
                [218, y, 50],
                if total > 0 {
                    format!("{:.1}%", share * 100.)
                } else {
                    "—".into()
                },
                11,
                1,
                INK,
            );
            let cache = hit(Some(t.cache_input), Some(t.cached));
            for (x, w, label, value) in [
                (
                    12,
                    82,
                    self.l("输入", "In"),
                    count(Some(t.input)).into_owned(),
                ),
                (
                    96,
                    82,
                    self.l("输出", "Out"),
                    count(Some(t.output)).into_owned(),
                ),
                (
                    180,
                    88,
                    self.l("命中", "Cache"),
                    format!("{cache}{}", if t.partial { "*" } else { "" }),
                ),
            ] {
                self.text(
                    [x, y + 17, w],
                    format!("{label}  {value}"),
                    10,
                    i32::from(x == 180),
                    MUTED,
                );
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn overview_has_two_dividers_and_ends_at_the_total() {
        let mut scene = Scene::default();
        let snapshot = Snapshot {
            samples: 1,
            ..Default::default()
        };
        let mut view = View::new(&snapshot, true);
        view.fields[3] = "unused status".into();
        view.fields[4] = "23:59:59".into();
        scene.overview(&snapshot, &view);
        let boxes = || scene.items.iter().filter(|item| item.kind == 1);
        assert_eq!(boxes().filter(|item| item.w == 1).count(), 2);
        assert_eq!(boxes().filter(|item| item.h == 1).count(), 9);
        for t in scene.items.iter().filter(|item| item.kind == 0) {
            assert!(!t.text.starts_with(view.fields[3].as_bytes()));
            assert!(!t.text.starts_with(view.fields[4].as_bytes()));
        }
    }

    #[test]
    fn only_six_metric_icons_show_help_and_the_current_values_stay_visible() {
        let s = Snapshot {
            samples: 1,
            ..Default::default()
        };
        let mut p = Panel::default();
        for zh in [true, false] {
            let mut scene = Scene::default();
            let v = View::new(&s, zh);
            scene.render(&mut p, &s, &v, zh);
            let height = scene.height;
            let idle = scene.items.len();
            assert_eq!(
                scene
                    .items
                    .iter()
                    .filter(|item| item.kind == 3 && item.w == 6)
                    .count(),
                6
            );
            for (row, metric) in HELP.iter().enumerate() {
                let y = ROW_TOP + ROW_HEIGHT * row as i32 + 11;
                let x = scene.info_centers[row];
                assert!(scene.hover(x, y));
                assert!(!scene.hover(x + 3, y + 2));
                assert_eq!(scene.help, Some(row));
                assert!(scene.pick(x, y).is_none());
                scene.render(&mut p, &s, &v, zh);
                assert_eq!(scene.height, height);
                let tip = scene.items.last().unwrap();
                assert_eq!(tip.kind, TOOLTIP);
                assert_eq!(tip.x, x);
                assert_eq!(tip.y, y - INFO_RADIUS - 2);
                assert!(tip.y - 42 >= 30);
                let copy = if zh { metric.0 } else { metric.1 };
                let lines = copy.lines().count();
                assert!((1..=2).contains(&lines));
                assert_eq!(scene.items.len(), idle + 2);
                let values = || {
                    scene
                        .items
                        .iter()
                        .filter(|t| t.kind == 0 && t.style & MEASUREMENT != 0)
                };
                assert_eq!(values().filter(|t| t.y == y).count(), 2);
                assert_eq!(values().count(), 18);
                assert!(tip.text.starts_with(copy.as_bytes()));
            }
            for row in 6..9 {
                scene.hover(scene.info_centers[0], ROW_TOP + ROW_HEIGHT * row + 11);
                assert_eq!(scene.help, None);
            }
            scene.render(&mut p, &s, &v, zh);
            assert_eq!(scene.items.len(), idle);
        }
    }
    #[test]
    fn help_targets_follow_short_and_long_labels() {
        let s = Snapshot {
            samples: 1,
            ..Default::default()
        };
        let mut p = Panel::default();
        for zh in [true, false] {
            let mut scene = Scene::default();
            let view = View::new(&s, zh);
            scene.render(&mut p, &s, &view, zh);
            let request = scene.info_centers[1];
            let duration = scene.info_centers[4];
            assert!(duration + INFO_RADIUS < request);
            let y = ROW_TOP + 4 * ROW_HEIGHT + 11;
            assert!(scene.hover(duration, y));
            assert_eq!(scene.help, Some(4));
            assert!(scene.hover(request, y));
            assert_eq!(scene.help, None);
            for (row, x) in scene.info_centers.iter().enumerate() {
                let y = ROW_TOP + row as i32 * ROW_HEIGHT + 11;
                assert!(
                    scene
                        .items
                        .iter()
                        .any(|i| i.kind == 3 && i.w == INFO_RADIUS && i.x == *x && i.y == y)
                );
                assert!(x + INFO_RADIUS < 105);
            }
        }
    }

    #[test]
    fn moving_off_an_icon_switching_tabs_or_losing_data_clears_help() {
        let s = Snapshot {
            samples: 1,
            ..Default::default()
        };
        let v = View::new(&s, true);
        let mut p = Panel::default();
        let mut scene = Scene::default();
        scene.render(&mut p, &s, &v, true);
        let icon_x = scene.info_centers[0];
        for (x, y) in [(16, 80), (110, 80), (93, 80), (icon_x, 59), (-1, -1)] {
            assert!(scene.hover(icon_x, 80));
            assert!(scene.hover(x, y));
            assert_eq!(scene.help, None);
        }
        scene.hover(icon_x, 80);
        p.tab = Tab::History;
        scene.render(&mut p, &s, &v, true);
        assert_eq!(scene.help, None);
        p.tab = Tab::Overview;
        scene.render(&mut p, &s, &v, true);
        scene.hover(icon_x, 80);
        scene.render(&mut p, &Snapshot::unselected(), &v, true);
        assert_eq!(scene.help, None);
        assert!(!scene.hover(icon_x, 80));
    }

    #[test]
    fn overview_shows_units_for_rates_and_timing_but_not_token_counts() {
        let mut s = Snapshot {
            samples: 1,
            input: 6_870_000,
            output: 30_950,
            ..Default::default()
        };
        s.previous.at = 1;
        s.previous.input = Some(55_110_000);
        s.previous.output = Some(449);
        s.previous.tps = Some(15.0);
        s.previous.first = Some(9430);
        s.previous.decode = Some(56.5);
        s.history.timed.ms = 1_740_570;
        s.history.requests.ms = 1000;
        s.history.requests.output = 22;
        for zh in [true, false] {
            let mut scene = Scene {
                zh,
                ..Default::default()
            };
            scene.overview(&s, &View::new(&s, zh));
            let values: Vec<_> = scene
                .items
                .iter()
                .filter(|item| item.kind == 0 && item.style & MEASUREMENT != 0)
                .map(|item| {
                    std::ffi::CStr::from_bytes_until_nul(&item.text)
                        .unwrap()
                        .to_str()
                        .unwrap()
                })
                .collect();
            assert_eq!(values.len(), 18);
            assert_eq!(values[0], "15.0 tok/s");
            assert_eq!(values[3], "22.0 tok/s");
            assert_eq!(values[4], "≈56.5 tok/s");
            assert_eq!(values[5], "—");
            assert_eq!(values[6], if zh { "9.43 秒" } else { "9.43 s" });
            assert_eq!(values[9], if zh { "1,741 秒" } else { "1,741 s" });
            assert_eq!(values[11], "0.0%");
            assert_eq!(
                &values[12..],
                ["55.11M", "6.87M", "449", "30.95K", "55.11M", "6.9M"]
            );
        }
    }

    #[test]
    fn request_list_and_detail_keep_the_entire_model_slug() {
        let mut scene = Scene::default();
        let mut data = Details::default();
        let name = format!("codex-proxy/{}", "W".repeat(52));
        data.record(Request {
            number: 1,
            model: name.clone().into(),
            ..Default::default()
        });
        for selected in [None, Some(1)] {
            let mut panel = Panel {
                selected,
                ..Default::default()
            };
            scene.items.clear();
            scene.requests(&mut panel, &data);
            let lines: Vec<_> = scene.items.iter().filter(|t| t.style == MONO).collect();
            assert_eq!(lines.len(), 2);
            let shown: Vec<_> = lines
                .iter()
                .flat_map(|t| t.text.iter().copied().take_while(|&b| b != 0))
                .collect();
            assert_eq!(shown, name.as_bytes());
        }
    }
}
