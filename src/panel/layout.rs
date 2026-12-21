use super::*;

// Palette indexes match panel.h. For text, h is the font size and style
// encodes alignment (0 left, 1 right, 2 center) and semibold (4).
const INK: i32 = 0;
const MUTED: i32 = 1;
const BLUE: i32 = 2;
const STRIP: i32 = 3;
const RULE: i32 = 4;
const TINT: i32 = 5;
const WARN: i32 = 6;
const SURFACE: i32 = 7;
const MINT: i32 = 8;
const CONTROL: i32 = 9;
const ACTIVE: i32 = 10;
const OUTLINE: i32 = 11;
const WAVE: i32 = 12;
const SECONDARY: i32 = 13;
const HONEY: i32 = 14;
const QUIET: i32 = 15;
const BOLD: i32 = 4;
const RIGHT: i32 = 1;
const CENTER: i32 = 2;
const MONO: i32 = 8;
// Draw a measurement as one line, with a lighter unit after the space.
const MEASUREMENT: i32 = 16;
// Validated model slugs are ASCII, at most 64 characters. Fixed-width type
// gives even the widest names room in at most two lines on either platform.
const MODEL_COLUMNS: usize = 36;
const INFO_RADIUS: i32 = 5;
const BODY_TOP: i32 = 31;
const BODY_HEIGHT: i32 = 265;
const FOOTER: i32 = 225;
const ROW_TOPS: [i32; 9] = [40, 63, 86, 112, 135, 158, 184, 207, 232];
const AREA: i32 = 8;
const OVERVIEW_SIZE: i32 = 12;

// The native renderer fits the bubble to the actual font on each display.
const TOOLTIP: i32 = 5;
const CLIP: i32 = 6;
const UNCLIP: i32 = 7;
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
    origin: i32,
    pub(super) hovered: Option<usize>,
    pub(super) height: i32,
    pub(super) scroll_limit: i32,
    pub(super) scroll_step: i32,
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
#[derive(Clone, Copy)]
struct ListArea {
    top: i32,
    height: i32,
    step: i32,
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
        // Paint and hit targets share one origin, including the optional notice.
        let y = y + self.origin;
        let h = if kind == 2 || kind == AREA {
            h + self.origin
        } else {
            h
        };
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
        self.rect([14, y, 252, 1], 0, RULE);
    }
    fn hot(&mut self, rect: [i32; 4], action: Action) {
        self.hits.push((self.items.len(), action));
        self.add(4, rect, 0, 0, "");
    }
    fn outlined(&mut self, [x, y, w, h]: [i32; 4], bg: i32) {
        self.rect([x, y, w, h], 6, OUTLINE);
        self.rect([x + 1, y + 1, w - 2, h - 2], 5, bg);
    }
    fn selected(&mut self, [x, y, w, h]: [i32; 4]) {
        self.rect([x, y + 1, w, h], 6, OUTLINE);
        self.rect([x, y, w, h], 6, ACTIVE);
    }
    fn button(&mut self, [x, y, w]: [i32; 3], s: &str, a: Action) {
        let rect = [x, y - 11, w, 22];
        self.outlined(rect, STRIP);
        self.text([x + 2, y, w - 4], s, 11, CENTER, INK);
        self.hot(rect, a);
    }
    fn notice(&mut self, y: i32, glyph: &str, message: &str, error: bool) {
        self.add(
            3,
            [140, y - 17, 17, 0],
            0,
            if error { HONEY } else { STRIP },
            "",
        );
        self.text(
            [123, y - 17, 34],
            glyph,
            18,
            CENTER,
            if error { WARN } else { BLUE },
        );
        self.text([10, y + 19, 260], message, 12, CENTER, MUTED);
    }
    pub(super) fn render(&mut self, p: &mut Panel, s: &Snapshot, view: &View, zh: bool) {
        self.zh = zh;
        self.items.clear();
        self.hits.clear();
        self.origin = 0;
        self.height = BODY_TOP + BODY_HEIGHT;
        if !matches!(p.tab, Tab::History | Tab::Requests) || p.selected.is_some() {
            self.hovered = None;
        }
        self.info_centers.fill(0);
        if p.tab != Tab::Overview {
            self.help = None;
        }
        self.scroll_limit = 0;
        self.scroll_step = 0;
        let missing = s.no_selection
            || s.unavailable
            || s.catching_up
            || (s.samples == 0 && s.previous.at == 0);
        if missing {
            self.height = 35;
            self.help = None;
            self.rule(0);
            let message = if s.unavailable {
                self.l("暂时无法读取会话数据", "Session data unavailable")
            } else if s.no_selection {
                self.l("请选择一个本地会话", "Select a local chat")
            } else if s.catching_up {
                self.l("正在补算会话用量…", "Catching up…")
            } else {
                &view.fields[3]
            };
            self.text(
                [14, 17, 252],
                message,
                11,
                0,
                if view.warning { WARN } else { MUTED },
            );
            return;
        }
        let tabs = [
            (self.l("概览", "Overview"), Tab::Overview),
            (self.l("历史", "History"), Tab::History),
            (self.l("请求", "Requests"), Tab::Requests),
            (self.l("子任务", "Agents"), Tab::Tasks),
        ];
        let widths = [63, 63, 63, 64];
        // Keep the rounded segments clear of the outer corners when opening upward.
        self.rect([10, 3, 260, 26], 8, CONTROL);
        let mut left = 12;
        for ((name, tab), w) in tabs.into_iter().zip(widths) {
            let active = p.tab == tab;
            if active {
                self.selected([left, 5, w, 22]);
            }
            self.text(
                [left + 1, 16, w - 2],
                name,
                11,
                CENTER | if active { BOLD } else { 0 },
                if active { INK } else { MUTED },
            );
            self.hot([left - 1, 3, w + 1, 26], Action::Tab(tab));
            left += w + 1;
        }
        self.origin = BODY_TOP;
        if p.tab == Tab::Overview {
            let status = if s.partial {
                Some(self.l(
                    "部分用量缺失，未知值显示为 —",
                    "Partial usage. Missing values show —",
                ))
            } else if s.cache_unknown || s.previous.partial_cache {
                Some(self.l(
                    "* 仅统计有缓存记录的请求",
                    "* Only requests with cache data",
                ))
            } else if !s.generating && !view.live && view.fields[1] == "—" {
                Some(view.fields[3].as_ref())
            } else {
                None
            };
            if let Some(msg) = status {
                self.rect(
                    [10, 2, 260, 20],
                    5,
                    if view.warning { HONEY } else { STRIP },
                );
                self.text(
                    [14, 12, 252],
                    msg,
                    11,
                    0,
                    if view.warning { WARN } else { MUTED },
                );
                self.origin += 22;
                self.height += 22;
            }
            self.overview(s, view);
            return;
        }
        let Some(d) = p.data.clone() else {
            self.notice(
                125,
                "◌",
                self.l("正在读取请求…", "Loading requests…"),
                false,
            );
            return;
        };
        if d.rows.is_empty() {
            self.notice(
                125,
                "≡",
                self.l("还没有已完成的请求", "No settled requests"),
                false,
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
        self.rule(FOOTER);
        let (msg, c) = match p.message {
            Some(true) => (self.l("导出成功", "Saved").to_owned(), MINT),
            Some(false) => (self.l("导出失败", "Save failed").to_owned(), WARN),
            None if let Some(task) = p.task => (
                format!("{} · {n}{}", self.task(task), self.l(" 条", "")),
                MUTED,
            ),
            None => (
                format!(
                    "{n} {}",
                    self.l("条请求", if n == 1 { "request" } else { "requests" })
                ),
                MUTED,
            ),
        };
        self.text(
            [14, 245, if p.task.is_some() { 108 } else { 145 }],
            msg,
            11,
            0,
            c,
        );
        if n > 0 {
            if p.task.is_some() {
                self.text([122, 245, 34], self.l("全部", "All"), 11, CENTER, BLUE);
                self.hot([122, 233, 34, 23], Action::Tab(Tab::Requests))
            }
            self.outlined([165, 233, 101, 23], SURFACE);
            self.rect([212, 237, 1, 15], 0, OUTLINE);
            for (x, w, txt, json) in [(165, 47, "CSV", false), (213, 53, "JSON", true)] {
                self.text([x, 245, w], txt, 11, CENTER, INK);
                self.hot([x, 233, w, 23], Action::Export(json));
            }
        }
    }
    // Only emit intersecting rows. Native renderers clip their pixels and we
    // trim the corresponding hit areas to the same bounds in list_hot.
    fn begin_list(
        &mut self,
        scroll: &mut f64,
        count: usize,
        area: ListArea,
    ) -> impl Iterator<Item = (usize, i32)> + use<> {
        let ListArea { top, height, step } = area;
        let content = i32::try_from(count)
            .unwrap_or(i32::MAX)
            .saturating_mul(step);
        let offset = self.list_clip(scroll, content, area);
        let first = offset / step;
        let end = (offset + height).min(content);
        let rows = end / step + i32::from(end % step != 0);
        (first..rows).map(move |index| (index as usize, top + (index * step - offset)))
    }
    fn list_clip(
        &mut self,
        scroll: &mut f64,
        content: i32,
        ListArea { top, height, step }: ListArea,
    ) -> i32 {
        self.scroll_limit = (content - height).max(0);
        *scroll = scroll.clamp(0., f64::from(self.scroll_limit));
        let offset = scroll.round() as i32;
        if self.scroll_limit > 0 {
            self.scroll_step = step;
            let thumb = ((height * height) / content).max(14);
            let y =
                top + ((height - thumb) as i64 * offset as i64 / self.scroll_limit as i64) as i32;
            self.rect([275, top, 2, height], 1, STRIP);
            self.rect([275, y, 2, thumb], 1, MUTED);
        }
        self.add(CLIP, [8, top, 264, height], 0, 0, "");
        offset
    }
    fn list_hot(&mut self, area: ListArea, y: i32, h: i32, action: Action) {
        let top = y.max(area.top);
        let bottom = (y + h).min(area.top + area.height);
        self.hot([8, top, 264, bottom - top], action);
    }
    fn end_list(&mut self) {
        self.add(UNCLIP, [0; 4], 0, 0, "");
    }
    pub(super) fn hover_data(&mut self, x: i32, y: i32) -> bool {
        let next = match self.pick(x, y) {
            Some(Action::Select(n)) => Some(n),
            _ => None,
        };
        let changed = self.hovered != next;
        self.hovered = next;
        changed
    }
    pub(super) fn hover(&mut self, x: i32, y: i32) -> bool {
        let hovered = self.info_centers.iter().enumerate().position(|(i, &cx)| {
            cx > 0 && (x - cx).abs() < 9 && (y - self.origin - ROW_TOPS[i] - 12).abs() < 10
        });
        let changed = self.help != hovered;
        self.help = hovered;
        changed
    }
    fn info_icon(&mut self, row: usize, active: bool) {
        let x = if self.zh { 71 } else { 94 };
        let y = ROW_TOPS[row] + 12;
        self.info_centers[row] = x;
        let rim = if active { BLUE } else { SECONDARY };
        self.add(3, [x, y, INFO_RADIUS, 0], 0, rim, "");
        self.add(3, [x, y, INFO_RADIUS - 1, 0], 0, SURFACE, "");
        self.text([x - 4, y, 8], "i", 9, CENTER | BOLD, rim);
    }
    // Reserve the unit lane even for an integer or a missing value.
    fn reading(&mut self, [x, y, w]: [i32; 3], value: &str, size: i32, style: i32, c: i32) {
        let (number, suffix) = if let Some((a, b)) = value.split_once(' ') {
            (a, b)
        } else if value.ends_with(['K', 'M', '%']) {
            value.split_at(value.len() - 1)
        } else {
            (value, "")
        };
        let lane = if suffix == "tok/s" { 28 } else { 11 };
        self.text([x, y, w - lane], number, size, RIGHT | style, c);
        if !suffix.is_empty() {
            let muted = matches!(suffix, "秒" | "s" | "tok/s");
            let gap = if muted { 2 } else { 0 };
            self.text(
                [x + w - lane + gap, y + 1, lane - gap],
                suffix,
                10,
                0,
                if muted { MUTED } else { c },
            )
        }
    }
    fn overview(&mut self, s: &Snapshot, v: &View) {
        let f = &v.fields;
        self.text([14, 15, 88], self.l("速度", "Speed"), 11, BOLD, INK);
        self.text([14, 29, 88], "tok/s", 10, 0, MUTED);
        let ended = if s.previous.at > 0 {
            f[6].trim_end_matches(" 完成")
        } else {
            "—"
        };
        let turns = if self.zh {
            f[29].to_string()
        } else {
            format!(
                "{} {}",
                grouped(s.history.completed),
                if s.history.completed == 1 {
                    "turn"
                } else {
                    "turns"
                }
            )
        };
        for (x, title, sub) in [
            (100, f[5].as_ref(), ended),
            (188, self.l("当前会话", "Session"), turns.as_str()),
        ] {
            self.text([x, 15, 66], title, 11, RIGHT | BOLD, INK);
            self.text([x, 29, 66], sub, 10, RIGHT, MUTED);
        }
        let rows = [
            (self.l("问答均速", "Turn avg."), 8, 27),
            (self.l("请求均速", "Request avg."), 12, 31),
            (self.l("生成速度", "Decode"), 14, 33),
            (self.l("首字延迟", "First token"), 16, 35),
            (self.l("问答耗时", "Duration"), 18, 37),
            (self.l("缓存命中", "Cache hit"), 20, 39),
            (self.l("输入", "Input"), 21, 40),
            (self.l("输出", "Output"), 22, 41),
            (self.l("合计 Token", "Total tokens"), 23, 42),
        ];
        for (i, (label, prev, total)) in rows.into_iter().enumerate() {
            let top = ROW_TOPS[i];
            let y = top + 12;
            let bold = if i == 8 { BOLD } else { 0 };
            if matches!(i, 0 | 3 | 6) {
                self.rule(top - 1)
            }
            if i == 8 {
                self.rect([10, top, 260, 25], 6, STRIP)
            }
            let active = self.help == Some(i);
            let width = if i < 6 {
                if self.zh { 49 } else { 72 }
            } else {
                85
            };
            self.text(
                [14, y, width],
                label,
                11,
                bold,
                if active {
                    BLUE
                } else if i == 8 {
                    INK
                } else {
                    MUTED
                },
            );
            if i < 6 {
                self.info_icon(i, active)
            }
            for (x, k, partial) in [
                (108, prev, s.previous.partial_cache),
                (196, total, s.cache_unknown),
            ] {
                let raw = f[k].as_ref();
                let flagged = i == 5 && partial && raw != "—";
                let val = if flagged {
                    format!("*{raw}").into()
                } else if i < 3 {
                    std::borrow::Cow::Borrowed(raw.trim_end_matches(" tok/s"))
                } else if (i == 3 || i == 4) && self.zh && raw != "—" {
                    format!("{} 秒", raw.trim_end_matches(" s")).into()
                } else {
                    raw.into()
                };
                let c = if raw == "—" {
                    SECONDARY
                } else if flagged {
                    WARN
                } else if i == 5 && k == total {
                    MINT
                } else {
                    INK
                };
                self.reading([x, y, 69], val.as_ref(), OVERVIEW_SIZE, bold, c);
            }
        }
        if let Some(row) = self.help.filter(|&i| i < HELP.len()) {
            let copy = self.l(HELP[row].0, HELP[row].1);
            let top = ROW_TOPS[row];
            let first = if row == 0 {
                2
            } else {
                ROW_TOPS[row.saturating_sub(copy.lines().count())] + 1
            };
            self.rect([10, first, 98, top - first], 0, SURFACE);
            self.add(
                TOOLTIP,
                [self.info_centers[row], top + 5, 98, 10],
                6,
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
        self.outlined([191, 10, 75, 22], STRIP);
        self.text([194, 21, 54], options[p.range], 11, CENTER, INK);
        let (edge, mid) = if p.range_open { (23, 19) } else { (19, 23) };
        self.add(2, [249, edge, 253, mid], 1, MUTED, "");
        self.add(2, [253, mid, 257, edge], 1, MUTED, "");
        self.hot([191, 10, 75, 22], Action::ToggleRange);
        if !p.range_open {
            return;
        }
        self.outlined([172, 35, 94, 82], SURFACE);
        for (i, label) in options.iter().enumerate() {
            let y = 51 + i as i32 * 25;
            let active = i == p.range;
            if active {
                self.rect([176, y - 12, 86, 24], 5, TINT);
                self.text([180, y, 16], "✓", 11, CENTER, BLUE)
            }
            self.text(
                [203, y, 58],
                label,
                11,
                if active { BOLD } else { 0 },
                if active { BLUE } else { INK },
            );
            self.hot([173, y - 12, 92, 25], Action::Range(i));
        }
    }
    fn history(&mut self, p: &Panel, d: &Details, s: &Snapshot, v: &View) {
        let title = self.l("主会话请求速度", "Main request speed");
        let end_title = if self.zh { 96 } else { 128 };
        self.text([14, 21, end_title - 14], title, 11, BOLD, INK);
        self.text([end_title + 3, 22, 32], "tok/s", 10, 0, MUTED);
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
            let peak = pts.iter().map(|p| p.1).fold(1., f64::max);
            // Leave headroom above the peak and keep a round midpoint tick.
            let magnitude = 10_f64.powf(peak.log10().floor());
            let tick = if peak < 2.5 * magnitude {
                magnitude / 4.
            } else {
                magnitude
            };
            let max = (peak * 1.1 / (2. * tick)).ceil() * 2. * tick;
            let span = (last.end - first.end).max(1);
            for i in 0..=2 {
                let y = 40 + i * 30;
                self.text(
                    [9, y, 23],
                    if i == 2 {
                        "0".into()
                    } else {
                        speed(Some(max * (2 - i) as f64 / 2.))
                    },
                    10,
                    RIGHT,
                    MUTED,
                );
                self.rect([36, y, 229, 1], 0, RULE);
            }
            let points: Vec<_> = pts
                .iter()
                .map(|(r, val)| {
                    let x = 261 - ((last.end - r.end) * 224 / span) as i32;
                    let y = 100 - (val * 60. / max).round() as i32;
                    (x, y)
                })
                .collect();
            for pair in points.windows(2) {
                let (x1, y1) = pair[0];
                let (x2, y2) = pair[1];
                self.add(AREA, [x1, y1, x2, y2], 100 + self.origin, WAVE, "");
            }
            let mut prev = None;
            let mut tip = None;
            for ((r, val), (x, y)) in pts.iter().zip(points) {
                if let Some((px, py)) = prev {
                    self.add(2, [px, py, x, y], 2, WAVE, "");
                }
                let selected = self.hovered == Some(r.number) && !p.range_open;
                if selected {
                    tip = Some((x, y, format!("{}   {:.1} tok/s", time(r.end), val)))
                }
                self.add(
                    3,
                    [
                        x,
                        y,
                        if selected {
                            4
                        } else if r.number == last.number {
                            3
                        } else {
                            2
                        },
                        0,
                    ],
                    0,
                    WAVE,
                    "",
                );
                self.hot([x - 5, y - 6, 11, 13], Action::Select(r.number));
                prev = Some((x, y));
            }
            if first.end != last.end {
                self.text([36, 111, 86], time(first.end), 10, 0, MUTED)
            }
            self.text([180, 111, 86], time(last.end), 10, RIGHT, MUTED);
            if let Some((x, y, copy)) = tip {
                let left = (x - 57).clamp(10, 156);
                let y = y.max(61);
                self.rect([left, y - 27, 114, 20], 5, INK);
                self.text([left + 3, y - 17, 108], copy, 10, CENTER, SURFACE)
            }
        } else {
            self.text(
                [10, 80, 260],
                self.l("所选时段内暂无有效计时", "No timed requests in range"),
                11,
                CENTER,
                MUTED,
            )
        }
        self.rule(126);
        self.rule(185);
        self.text([14, 139, 62], self.l("上一轮", "Last turn"), 11, BOLD, INK);
        self.text([14, 196, 62], self.l("当前会话", "Session"), 11, BOLD, INK);
        let prev = s.previous;
        let ms = prev
            .duration
            .filter(|&t| prev.requests.ms > 0 && prev.requests.ms <= t);
        let h = s.history;
        for (i, (k, val)) in [
            (
                self.l("末次请求", "Final request"),
                v.fields[10].to_string(),
            ),
            (
                self.l("请求耗时", "Request time"),
                self.duration_label(ms.map(|_| prev.requests.ms)),
            ),
            (
                self.l("其余耗时", "Other time"),
                self.duration_label(ms.map(|t| t - prev.requests.ms)),
            ),
            (
                self.l("生成样本 / 有效请求", "Decode / timed"),
                format!(
                    "{} / {}",
                    grouped(h.decodes.samples),
                    grouped(h.requests.samples)
                ),
            ),
            (self.l("请求总数", "All requests"), grouped(s.samples)),
        ]
        .into_iter()
        .enumerate()
        {
            let y = [139, 157, 175, 196, 214][i];
            self.text([80, y, 107], k, 11, 0, MUTED);
            self.text(
                [190, y, 76],
                val,
                11,
                RIGHT | if i < 3 { MEASUREMENT } else { 0 },
                INK,
            );
        }
        self.range_selector(p);
    }
    fn model_label(&mut self, r: &Request, y: i32, ink: i32) {
        let label = model(r);
        let (first, rest) = label.split_at(label.floor_char_boundary(MODEL_COLUMNS));
        self.text([14, y, 252], first, 10, MONO, ink);
        if !rest.is_empty() {
            self.text([14, y + 14, 252], rest, 10, MONO, ink);
        }
    }
    // With one wrapped model the window still fits five complete requests.
    fn request_area(rows: &[&Request]) -> ListArea {
        let wrapped = rows.iter().any(|r| r.model.len() > MODEL_COLUMNS);
        ListArea {
            top: 29,
            height: 190,
            step: if wrapped { 35 } else { 38 },
        }
    }
    fn request_height(r: &Request, area: ListArea) -> i32 {
        if r.model.len() > MODEL_COLUMNS {
            50
        } else {
            area.step
        }
    }
    pub(super) fn offset_for_request(rows: &[&Request], number: usize) -> f64 {
        let Some(i) = rows.iter().position(|r| r.number == number) else {
            return 0.;
        };
        let area = Self::request_area(rows);
        f64::from(
            (rows[..=i]
                .iter()
                .map(|r| Self::request_height(r, area))
                .sum::<i32>()
                - area.height)
                .max(0),
        )
    }
    fn requests(&mut self, p: &mut Panel, d: &Details) -> usize {
        let rows = p.filtered(d);
        if let Some(row) = rows.iter().find(|r| Some(r.number) == p.selected) {
            self.request_detail(row);
            return rows.len();
        }
        p.selected = None;
        if rows.is_empty() {
            self.notice(
                99,
                "≡",
                self.l(
                    "此来源最近没有请求记录",
                    "No recent requests for this source",
                ),
                false,
            );
            self.button(
                [94, 155, 92],
                self.l("查看全部请求", "All requests"),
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
        let cols = [(14, 56), (73, 66), (144, 55), (202, 64)];
        for (i, (title, sort)) in [
            (self.l("时间", "Time"), Sort::Time),
            (self.l("速度 (tok/s)", "Speed (tok/s)"), Sort::Speed),
            (self.l("耗时 (秒)", "Sec."), Sort::Duration),
            (self.l("Token", "Tokens"), Sort::Tokens),
        ]
        .into_iter()
        .enumerate()
        {
            let active = sort == p.sort;
            let (x, w) = cols[i];
            let arrow = if p.ascending { "↑" } else { "↓" };
            let name = if !active {
                title.to_owned()
            } else if i == 0 {
                format!("{title} {arrow}")
            } else {
                format!("{arrow} {title}")
            };
            self.text(
                [x, 15, w],
                name,
                10,
                if i > 0 { RIGHT } else { 0 },
                if active { BLUE } else { MUTED },
            );
            self.hot([x, 1, w, 27], Action::Sort(sort));
        }
        let area = Self::request_area(&rows);
        let height = rows.iter().map(|r| Self::request_height(r, area)).sum();
        let mut top = area.top - self.list_clip(&mut p.scroll, height, area);
        for (i, r) in rows.iter().enumerate() {
            let h = Self::request_height(r, area);
            let y = top;
            top += h;
            if top <= area.top {
                continue;
            }
            if y >= area.top + area.height {
                break;
            }
            if self.hovered == Some(r.number) {
                self.rect([8, y, 264, h], 6, TINT)
            } else if i % 2 == 0 {
                self.rect([8, y, 264, h], 6, STRIP)
            }
            self.list_hot(area, y, h, Action::Select(r.number));
            let slow = r.speed().is_some_and(|v| v < threshold);
            self.text([14, y + 11, 56], time(r.end), 12, 0, INK);
            self.text(
                [73, y + 11, 66],
                speed(r.speed()),
                12,
                RIGHT | if slow { BOLD } else { 0 },
                if slow { WARN } else { INK },
            );
            self.text(
                [144, y + 11, 55],
                duration(r.ms).trim_end_matches(" s"),
                12,
                RIGHT,
                INK,
            );
            self.reading(
                [202, y + 11, 65],
                count(Some(r.tokens())).as_ref(),
                12,
                0,
                INK,
            );
            self.model_label(r, y + 26, MUTED);
        }
        self.end_list();
        rows.len()
    }
    fn request_detail(&mut self, r: &Request) {
        self.text([10, 19, 45], self.l("‹ 返回", "‹ Back"), 11, CENTER, BLUE);
        self.hot([10, 8, 45, 22], Action::Back);
        let turn = r.turn.map_or_else(|| "—".into(), |v| v.to_string());
        let turn = if self.zh {
            format!("第 {turn} 轮")
        } else {
            format!("Turn {turn}")
        };
        self.text(
            [58, 19, 208],
            format!("#{}   {}   {turn}", r.number, self.task(r.task)),
            11,
            RIGHT | BOLD,
            INK,
        );
        let long = r.model.len() > MODEL_COLUMNS;
        self.model_label(r, if long { 38 } else { 40 }, MUTED);
        self.rule(if long { 64 } else { 52 });
        self.rule(if long { 144 } else { 139 });
        let tops = if long {
            [66, 104, 146, 184]
        } else {
            [55, 96, 142, 183]
        };
        let fields = [
            (
                self.l("开始", "Start"),
                r.ms.map_or_else(|| "—".into(), |ms| time(r.end - ms)),
            ),
            (self.l("结束", "End"), time(r.end)),
            (self.l("耗时", "Duration"), self.duration_label(r.ms)),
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
            (
                self.l("缓存命中", "Cache hit"),
                hit(Some(r.input), r.cached).into_owned(),
            ),
            (self.l("输入", "Input"), grouped(r.input)),
            (self.l("输出", "Output"), grouped(r.output)),
            (self.l("合计", "Total"), grouped(r.tokens())),
            (self.l("已缓存", "Cached"), num(r.cached)),
            (
                self.l("未缓存", "Uncached"),
                num(r.cached.map(|c| r.input - c)),
            ),
            (self.l("推理", "Reasoning"), num(r.reasoning)),
        ];
        for (i, (name, v)) in fields.into_iter().enumerate() {
            let (x, w) = [(14, 83), (103, 85), (195, 71)][i % 3];
            let y = tops[i / 3];
            self.text([x, y + 9, w], name, 10, 0, MUTED);
            let color = if v == "—" {
                SECONDARY
            } else if i == 5 {
                MINT
            } else {
                INK
            };
            self.text(
                [x, y + 25, w],
                v,
                12,
                MEASUREMENT | if matches!(i, 3 | 4 | 8) { BOLD } else { 0 },
                color,
            );
        }
    }
    fn tasks(&mut self, p: &mut Panel, d: &Details, s: &Snapshot) {
        let tasks: Vec<_> = d
            .tasks
            .iter()
            .enumerate()
            .filter(|(_, t)| t.samples > 0)
            .collect();
        let area = ListArea {
            top: 31,
            height: 192,
            step: 64,
        };
        self.text(
            [14, 17, 145],
            self.l("按来源查看用量", "Usage by source"),
            11,
            BOLD,
            INK,
        );
        self.text(
            [160, 17, 92],
            self.l("Token 占比", "Token share"),
            10,
            RIGHT,
            MUTED,
        );
        self.rule(30);
        let total = s.input + s.output;
        for (i, top) in self.begin_list(&mut p.scroll, tasks.len(), area) {
            let (task, t) = tasks[i];
            let y = top + 15;
            if i > 0 {
                self.rule(top)
            }
            self.list_hot(area, top, area.step, Action::Task(task));
            self.text([14, y, 58], self.task(task), 12, BOLD, INK);
            self.rect([74, top + 10, 1, 10], 0, OUTLINE);
            let label = self.l(
                "次请求",
                if t.samples == 1 {
                    "request"
                } else {
                    "requests"
                },
            );
            self.text(
                [83, y, 90],
                format!("{} {label}", grouped(t.samples)),
                11,
                0,
                MUTED,
            );
            let share = if total > 0 {
                ((t.input + t.output) as f64 / total as f64).clamp(0., 1.)
            } else {
                0.
            };
            let percent = if total > 0 {
                format!("{:.1}%", share * 100.)
            } else {
                "—".into()
            };
            self.reading([178, y, 75], &percent, 12, BOLD, BLUE);
            self.text([255, y, 12], "›", 15, CENTER, SECONDARY);
            self.rect([14, top + 28, 252, 5], 2, CONTROL);
            if share > 0. {
                self.rect(
                    [14, top + 28, (252. * share).round().max(1.) as i32, 5],
                    2,
                    if task == 0 { WAVE } else { QUIET },
                )
            }
            let cache = hit(Some(t.cache_input), Some(t.cached));
            let partial = t.partial && cache != "—";
            for (x, w, word, amount, color) in [
                (
                    14,
                    94,
                    self.l("输入", "In"),
                    count(Some(t.input)).into_owned(),
                    INK,
                ),
                (
                    112,
                    82,
                    self.l("输出", "Out"),
                    count(Some(t.output)).into_owned(),
                    INK,
                ),
                (
                    198,
                    68,
                    self.l("命中", "Cache"),
                    if partial {
                        format!("*{cache}")
                    } else {
                        cache.into_owned()
                    },
                    if partial { WARN } else { INK },
                ),
            ] {
                let label_w = if self.zh {
                    22
                } else if x == 198 {
                    29
                } else {
                    17
                };
                self.text([x, top + 47, label_w], word, 10, 0, MUTED);
                self.text(
                    [x + label_w + 3, top + 47, w - label_w - 3],
                    amount,
                    10,
                    0,
                    color,
                );
            }
        }
        self.end_list();
    }
}
#[cfg(test)]
mod tests {
    use super::*;

    fn contents(t: &Item) -> &str {
        std::ffi::CStr::from_bytes_until_nul(&t.text)
            .unwrap()
            .to_str()
            .unwrap()
    }
    #[test]
    fn overview_groups_rows_on_two_fixed_numeric_edges() {
        let mut s = Snapshot {
            samples: 1,
            input: 6_870_000,
            output: 30_950,
            ..Default::default()
        };
        s.previous.at = 1;
        s.previous.input = Some(55_110_000);
        s.previous.output = Some(449);
        s.previous.tps = Some(15.);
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
            let cells = |i: usize| {
                scene
                    .items
                    .iter()
                    .filter(move |t| t.kind == 0 && t.y == ROW_TOPS[i] + 12 && t.style & RIGHT != 0)
            };
            let mut values = vec![];
            for i in 0..9 {
                let row: Vec<_> = cells(i).collect();
                assert_eq!(row.len(), 2);
                for (cell, edge) in row.iter().zip([166, 254]) {
                    assert_eq!(cell.x + cell.w, edge);
                    assert_eq!(cell.h, 12);
                    assert_eq!(cell.style & BOLD != 0, i == 8);
                    values.push(contents(cell))
                }
            }
            assert_eq!(values[0], "15.0");
            assert_eq!(values[3], "22.0");
            assert_eq!(values[4], "≈56.5");
            assert_eq!(values[5], "—");
            assert_eq!(values[6], "9.43");
            assert_eq!(values[9], "1,741");
            assert_eq!(
                &values[12..],
                ["55.11", "6.87", "449", "30.95", "55.11", "6.9"]
            );
            let words: Vec<_> = scene
                .items
                .iter()
                .filter(|t| t.kind == 0)
                .map(contents)
                .collect();
            assert_eq!(words.iter().filter(|s| **s == "tok/s").count(), 1);
            for unit in [if zh { "秒" } else { "s" }, "K", "M", "%"] {
                assert!(words.contains(&unit))
            }
            assert_eq!(
                scene
                    .items
                    .iter()
                    .filter(|t| t.kind == 1 && t.h == 1)
                    .count(),
                3
            );
        }
    }
    #[test]
    fn help_tracks_the_six_icon_centers_even_with_a_notice() {
        for zh in [true, false] {
            for partial in [false, true] {
                let s = Snapshot {
                    samples: 1,
                    partial,
                    previous: speedbar::Completed {
                        at: 1,
                        tps: Some(14.),
                        ..Default::default()
                    },
                    ..Default::default()
                };
                let mut p = Panel::default();
                let mut scene = Scene::default();
                let view = View::new(&s, zh);
                scene.render(&mut p, &s, &view, zh);
                let height = if partial { 318 } else { 296 };
                assert_eq!(scene.height, height);
                let x = if zh { 71 } else { 94 };
                assert_eq!(scene.info_centers, [x; 6]);
                for (i, metric) in HELP.iter().enumerate() {
                    let y = scene.origin + ROW_TOPS[i] + 12;
                    assert!(scene.hover(x, y));
                    assert!(!scene.hover(x + 3, y + 2));
                    assert_eq!(scene.help, Some(i));
                    assert!(scene.pick(x, y).is_none());
                    scene.render(&mut p, &s, &view, zh);
                    let tip = scene.items.last().unwrap();
                    assert_eq!((tip.kind, tip.x, tip.y), (TOOLTIP, x, y - 7));
                    assert_eq!(contents(tip), if zh { metric.0 } else { metric.1 });
                    assert!(tip.y - 42 >= BODY_TOP);
                    assert_eq!(scene.height, height);
                    assert!(scene.hover(x + 10, y));
                }
                for top in &ROW_TOPS[6..] {
                    assert!(!scene.hover(x, scene.origin + top + 12));
                }
                scene.hover(x, scene.origin + 52);
                p.tab = Tab::History;
                scene.render(&mut p, &s, &view, zh);
                assert_eq!(scene.help, None);
                p.tab = Tab::Overview;
                scene.render(&mut p, &s, &view, zh);
                scene.hover(x, scene.origin + 52);
                scene.render(&mut p, &Snapshot::unselected(), &view, zh);
                assert_eq!(scene.help, None);
                assert!(!scene.hover(x, 83));
            }
        }
    }
    #[test]
    fn detail_pairs_labels_with_values_in_reading_order() {
        let r = Request {
            number: 42,
            model: "m".repeat(64).into(),
            input: 14861,
            output: 208,
            ms: Some(4000),
            ..Default::default()
        };
        let mut scene = Scene {
            zh: true,
            ..Default::default()
        };
        scene.request_detail(&r);
        let body: Vec<_> = scene
            .items
            .iter()
            .filter(|t| t.kind == 0 && t.y >= 70)
            .collect();
        assert_eq!(body.len(), 24);
        for pair in body.as_chunks::<2>().0 {
            assert_eq!(pair[0].x, pair[1].x);
            assert_eq!(pair[1].y - pair[0].y, 16);
            assert!(pair[1].y + 8 <= FOOTER)
        }
        assert_eq!(
            body.iter()
                .step_by(2)
                .map(|t| contents(t))
                .collect::<Vec<_>>(),
            [
                "开始",
                "结束",
                "耗时",
                "请求速度",
                "生成速度",
                "缓存命中",
                "输入",
                "输出",
                "合计",
                "已缓存",
                "未缓存",
                "推理"
            ]
        );
    }
    #[test]
    fn only_wrapped_rows_get_extra_space_and_the_hit_map_follows() {
        let mut d = Details::default();
        for number in 1..=7 {
            d.record(Request {
                number,
                model: if number == 7 {
                    "m".repeat(64).into()
                } else {
                    "small".into()
                },
                ..Default::default()
            })
        }
        let mut p = Panel::default();
        let mut scene = Scene::default();
        scene.requests(&mut p, &d);
        assert_eq!(scene.scroll_limit, 50 + 6 * 35 - 190);
        for (y, n) in [(29, 7), (78, 7), (79, 6), (113, 6), (114, 5)] {
            assert!(matches!(scene.pick(30,y),Some(Action::Select(id)) if id==n));
        }
        assert_eq!(Scene::offset_for_request(&p.filtered(&d), 2), 35.);
    }

    #[test]
    fn range_and_rows_have_independent_hover_and_export_targets() {
        let mut d = Details::default();
        d.record(Request {
            number: 11,
            ms: Some(1000),
            output: 62,
            end: 10_000,
            ..Default::default()
        });
        let mut p = Panel {
            tab: Tab::History,
            data: Some(Arc::new(d)),
            ..Default::default()
        };
        let mut scene = Scene::default();
        let s = Snapshot {
            samples: 1,
            ..Default::default()
        };
        let view = View::new(&s, true);
        scene.render(&mut p, &s, &view, true);
        assert!(scene.hover_data(261, BODY_TOP + 53));
        scene.render(&mut p, &s, &view, true);
        assert!(
            scene
                .items
                .iter()
                .any(|it| contents(it).contains("62.0 tok/s"))
        );
        p.apply(Action::Tab(Tab::Requests));
        scene.render(&mut p, &s, &view, true);
        assert!(matches!(
            scene.pick(15, BODY_TOP + 30),
            Some(Action::Select(11))
        ));
        for (x, json) in [(185, false), (230, true)] {
            assert!(matches!(scene.pick(x,BODY_TOP+245),Some(Action::Export(j)) if j==json));
        }
        p.apply(Action::Task(3));
        scene.render(&mut p, &s, &view, true);
        assert!(matches!(
            scene.pick(135, BODY_TOP + 150),
            Some(Action::Tab(Tab::Requests))
        ));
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
