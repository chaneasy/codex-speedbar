//! Shared native field order: five header strings and two 19-field sections.
use crate::Snapshot;
use chrono::{DateTime, Local, Timelike};
use std::borrow::Cow;
type Text = Cow<'static, str>;
const EMPTY: &str = "—";
#[derive(Debug, PartialEq)]
pub struct View {
    pub fields: [Text; 43],
    pub live: bool,
    pub warning: bool,
}
fn local(zh: bool, en: &'static str, cn: &'static str) -> &'static str {
    if zh { cn } else { en }
}
pub fn time(ms: i64) -> String {
    let Some(t) = DateTime::from_timestamp_millis(ms) else {
        return String::new();
    };
    let t = t.with_timezone(&Local);
    format!("{:02}:{:02}:{:02}", t.hour(), t.minute(), t.second())
}
pub fn compact(mut n: f64, estimate: bool, unit: bool) -> Text {
    let prefix = if estimate { "≈" } else { "" };
    let suffix = if unit { " tok/s" } else { "" };
    if n < 0.05 {
        return if unit { "<0.1 tok/s" } else { "<0.1" }.into();
    }
    if n < 999.95 {
        return format!("{prefix}{n:.1}{suffix}").into();
    }
    for scale in ['k', 'M', 'G', 'T', 'P'] {
        n /= 1000.;
        if n < 99.95 {
            return format!("{prefix}{n:.1}{scale}{suffix}").into();
        }
        if n < 999.5 {
            return format!("{prefix}{n:.0}{scale}{suffix}").into();
        }
    }
    EMPTY.into()
}
pub fn count(n: Option<i64>) -> Text {
    let Some(n) = n else { return EMPTY.into() };
    if n < 1000 {
        return n.to_string().into();
    }
    let (step, unit) = if n >= 999995 { (10000, 'M') } else { (10, 'K') };
    let rounded = n / step + i64::from(n % step >= step / 2);
    let (whole, frac) = (rounded / 100, rounded % 100);
    let whole = grouped(whole);
    match frac {
        0 => format!("{whole}{unit}"),
        x if x % 10 == 0 => format!("{whole}.{}{unit}", x / 10),
        x => format!("{whole}.{x:02}{unit}"),
    }
    .into()
}
pub fn hit(input: Option<i64>, cached: Option<i64>) -> Text {
    match (input, cached) {
        (Some(i), Some(c)) if i > 0 => format!("{:.1}%", 100. * c as f64 / i as f64).into(),
        _ => EMPTY.into(),
    }
}
/// Format display integers only. Do not apply separators to exported data or IDs.
pub fn grouped(n: impl ToString) -> String {
    let mut digits = n.to_string();
    let mut pos = digits.len();
    let start = usize::from(digits.starts_with('-'));
    while pos > start + 3 {
        pos -= 3;
        digits.insert(pos, ',');
    }
    digits
}

/// Round only after summing milliseconds. Keep sub-second work distinct from zero.
pub fn duration(ms: Option<i64>) -> Text {
    match ms {
        Some(1..=999) => "<1 s".into(),
        Some(t) if t >= 0 => {
            let mut value = grouped(t / 1000 + i64::from(t % 1000 >= 500));
            value.push_str(" s");
            value.into()
        }
        _ => EMPTY.into(),
    }
}

pub fn seconds(ms: Option<i64>) -> Text {
    match ms {
        None => EMPTY.into(),
        Some(1..=4) => "<0.01 s".into(),
        Some(t) => format!("{:.2} s", t as f64 / 1000.).into(),
    }
}
fn tokens(dst: &mut [Text], i: Option<i64>, o: Option<i64>) {
    dst[0] = count(i);
    dst[1] = count(o);
    dst[2] = count(i.zip(o).map(|(i, o)| i + o));
}
impl View {
    pub fn new(s: &Snapshot, zh: bool) -> Self {
        let l = |en, cn| Text::Borrowed(local(zh, en, cn));
        let mut f: [Text; 43] = std::array::from_fn(|_| EMPTY.into());
        f[0] = l("Waiting", "等待测速");
        f[3] = l("Waiting for a reply", "等待回复完成");
        f[4] = "".into();
        f[5] = l("Last turn", "上一轮");
        f[6] = l("No completed turn", "暂无已完成问答");
        f[24] = l("Session", "整轮");
        f[25] = l("All activity", "当前会话累计");
        for i in [5, 24] {
            f[i + 2] = l("Turn avg.", "问答均速");
            f[i + 6] = l("Request avg.", "请求均速");
            f[i + 14] = l("Cache hit rate", "缓存命中率");
        }
        f[9] = l("Final request", "末次请求");
        f[13] = l("Final decode", "末次生成速度");
        f[15] = l("First token", "首字延迟");
        f[17] = l("Turn duration", "问答耗时");
        f[28] = l("Completed turns", "已完成问答");
        f[32] = l("Avg. decode", "生成均速");
        f[34] = l("Avg. first token", "平均首字延迟");
        f[36] = l("Total duration", "累计耗时");
        if s.no_selection || s.unavailable {
            f[6] = "".into();
            if s.unavailable {
                f[0] = l("Unavailable", "暂不可用");
                f[3] = l("Data unavailable", "数据暂不可用");
            } else {
                f[0] = l("No thread", "等待会话");
                f[3] = l("Select a local chat", "等待识别本地会话");
            }
            return Self {
                fields: f,
                live: false,
                warning: s.unavailable,
            };
        }
        let (p, h) = (&s.previous, &s.history);
        let avg = p.requests.value();
        let rate =
            |x: Option<f64>, approx| x.map(|v| compact(v, approx, true)).unwrap_or(EMPTY.into());
        let partial = || l("Cache hit (partial)", "缓存命中率（部分）");
        if p.at > 0 {
            f[6] = format!("{}{}", time(p.at), l("", " 完成")).into();
            f[8] = rate(p.tps, false);
            f[10] = rate(p.request, false);
            f[12] = rate(avg, false);
            f[14] = rate(p.decode, true);
            f[16] = seconds(p.first);
            f[18] = duration(p.duration);
            if p.partial_cache {
                f[19] = partial();
            }
            f[20] = hit(p.cache_input, p.cached);
            tokens(&mut f[21..24], p.input, p.output);
        }
        if s.cache_unknown {
            f[38] = partial();
        }
        f[2] = hit(
            Some(if s.cache_unknown {
                s.cache_input
            } else {
                s.input
            }),
            Some(s.cached),
        );
        f[39] = f[2].clone();
        if s.cache_unknown && f[2] != EMPTY {
            f[2] = format!("*{}", f[2]).into();
        }
        tokens(&mut f[40..], Some(s.input), Some(s.output));
        f[29] = format!("{}{}", grouped(h.completed), l("", " 轮")).into();
        f[31] = rate(h.requests.value(), false);
        f[33] = rate(h.decodes.value(), true);
        if h.requests.samples > 0 {
            f[32] = format!(
                "{} ({}/{})",
                f[32],
                grouped(h.decodes.samples),
                grouped(h.requests.samples)
            )
            .into();
        }
        if h.timed.ms > 0 {
            f[27] = compact(
                h.timed.output as f64 * 1000. / h.timed.ms as f64,
                false,
                true,
            );
            f[37] = duration(Some(h.timed.ms));
        }
        if h.latencies > 0 {
            f[35] = seconds(Some(h.first / h.latencies));
        }
        let mut shown = s.last_at;
        let live = s.live > 0. && !s.catching_up;
        if s.live > 0. {
            f[0] = l("Live", "实时");
            f[1] = compact(s.live, s.estimated, false);
            f[3] = if s.history_only {
                f[0] = l("Est.", "预估");
                l("Based on prior requests", "仅参考历史请求")
            } else if s.estimated {
                l("Est. request avg. this turn", "本轮请求均速，含估算")
            } else {
                l("Request avg. this turn", "本轮已完成请求均速")
            };
        } else if s.generating {
            f[0] = l("Measuring…", "正在测速");
            f[3] = l("Waiting for a sample", "等待有效速度样本");
        } else if let Some(x) = avg {
            f[0] = l("Avg", "均速");
            f[1] = compact(x, false, false);
            f[3] = l("Last turn request avg.", "上轮请求均速，含首字等待");
            shown = p.at;
        } else if let Some(x) = p.tps {
            f[0] = l("Turn", "上轮");
            f[1] = compact(x, false, false);
            f[3] = l("Includes waiting and tools", "含等待和工具耗时");
            shown = p.at;
        } else if let Some(x) = s.last
            && s.last_at > 0
        {
            f[0] = l("Last", "最近");
            f[1] = compact(x, false, false);
            f[3] = l("Last request incl. first wait", "最近请求，含首字等待");
        }
        if shown > 0 {
            f[4] = time(shown).into();
        }
        if s.catching_up {
            f[0] = l("Loading…", "正在补算");
            f[1] = EMPTY.into();
            f[2] = EMPTY.into();
            f[3] = l("Catching up…", "正在补算…");
        } else if s.partial {
            f[3] = l("Partial usage", "部分用量不可用");
        } else if s.cache_unknown || p.partial_cache {
            f[3] = l("Incomplete cache data", "部分缓存数据缺失");
        } else if !s.generating && s.samples > 0 && f[1] == EMPTY {
            f[3] = l("Waiting for valid timing", "等待可用的计时数据");
        }
        Self {
            fields: f,
            live,
            warning: !s.catching_up && (s.partial || s.cache_unknown || p.partial_cache),
        }
    }
    pub fn description(&self, zh: bool) -> String {
        use std::fmt::Write;
        let f = &self.fields;
        let mut s = String::with_capacity(800);
        let _ = write!(s, "Codex Speedbar {}", f[0]);
        if f[1] != EMPTY {
            let _ = write!(s, " {} tok/s", f[1]);
        }
        let _ = write!(s, ", {} {}", local(zh, "Cache hit", "缓存命中"), f[2]);
        for i in [5, 24] {
            let _ = write!(s, ", {}", f[i]);
            if !f[i + 1].is_empty() {
                let _ = write!(s, " {}", f[i + 1]);
            }
            for pair in f[i + 2..i + 16].as_chunks::<2>().0 {
                let _ = write!(s, ", {} {}", pair[0], pair[1]);
            }
            let names = if zh {
                ["输入 Token", "输出 Token", "合计 Token"]
            } else {
                ["Input tokens", "Output tokens", "Total tokens"]
            };
            for (j, k) in names.iter().enumerate() {
                let _ = write!(s, ", {k} {}", f[i + 16 + j]);
            }
        }
        let _ = write!(s, ", {}", f[3]);
        if !f[4].is_empty() {
            let _ = write!(s, " {}", f[4]);
        }
        s
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn duration_rounds_once_groups_digits_and_preserves_short_measurements() {
        for (ms, expected) in [
            (None, "—"),
            (Some(0), "0 s"),
            (Some(1), "<1 s"),
            (Some(999), "<1 s"),
            (Some(1499), "1 s"),
            (Some(1500), "2 s"),
            (Some(2499), "2 s"),
            (Some(2500), "3 s"),
            (Some(999_499), "999 s"),
            (Some(999_500), "1,000 s"),
            (Some(1_234_567_890), "1,234,568 s"),
            (Some(i64::MAX), "9,223,372,036,854,776 s"),
        ] {
            assert_eq!(duration(ms), expected);
        }
        assert_eq!(seconds(Some(2_150)), "2.15 s");
    }
}
