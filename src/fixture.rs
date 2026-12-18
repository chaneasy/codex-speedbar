//! The existing --self-test interface renders deterministic PNGs for UI review.
use crate::platform;
use speedbar::{
    Completed, History, Rate, Snapshot,
    motion::{Motion, icon},
    view::View,
};
use std::time::{Duration, Instant};
pub fn render() {
    platform::setup();
    let mut s = Snapshot {
        last_at: 1,
        input: 1250000,
        cached: 1177500,
        output: 24150,
        samples: 42,
        previous: Completed {
            at: 1,
            tps: Some(10.5),
            request: Some(48.6),
            decode: Some(62.4),
            requests: Rate {
                output: 210,
                ms: 6034,
                samples: 3,
            },
            cache_input: Some(10000),
            duration: Some(20000),
            first: Some(2150),
            input: Some(10000),
            output: Some(210),
            cached: Some(9080),
            ..Completed::default()
        },
        history: History {
            completed: 12,
            latencies: 12,
            first: 18120,
            timed: Rate {
                output: 24150,
                ms: 835600,
                samples: 12,
            },
            requests: Rate {
                output: 24150,
                ms: 610000,
                samples: 42,
            },
            decodes: Rate {
                output: 12120,
                ms: 200000,
                samples: 12,
            },
        },
        ..Snapshot::default()
    };
    let (mut zh, mut expanded, mut dark, mut up, mut reduced, mut ms) =
        (true, 1., false, false, false, 0);
    use crate::panel::{Panel, Tab};
    let mut tab = None;
    for arg in std::env::args().skip(2) {
        match arg.as_str() {
            "overview" => tab = Some(Tab::Overview),
            "requests" => tab = Some(Tab::Requests),
            "tasks" => tab = Some(Tab::Tasks),
            "up" => up = true,
            "dark" => dark = true,
            "reduced" => reduced = true,
            "partial" => {
                s.cache_unknown = true;
                s.cache_input = 1200000;
            }
            "error" => s = Snapshot::unavailable(),
            "wide" => {
                s.live = 999.9;
                s.estimated = true;
                s.cached = s.input;
            }
            "en" => zh = false,
            "compact" => expanded = 0.,
            "generation" => {
                s.last = Some(48.6);
                s.previous.first = Some(1200);
            }
            "live" => {
                s.last = Some(48.6);
                s.live = 52.3;
                s.estimated = true;
            }
            "measured" => {
                s.live = 52.3;
                s.estimated = false;
            }
            "waiting" => s = Snapshot::default(),
            _ => {
                if let Some((k, n)) = arg.split_once('=') {
                    let n = n.parse::<u32>().unwrap_or_default() as u64;
                    match k {
                        "open-ms" | "close-ms" => {
                            let mut d = Motion::default();
                            let start = Instant::now();
                            let open = k == "open-ms";
                            d.update(start, !open, true);
                            d.update(start, open, false);
                            expanded = d.update(start + Duration::from_millis(n), open, false);
                        }
                        "frame" => ms = n * 80,
                        "icon-ms" => ms = n,
                        _ => (),
                    }
                }
            }
        }
    }
    if let Some(tab) = tab {
        use speedbar::requests::{Details, Request};
        let mut d = Details::default();
        s.input = 0;
        s.output = 0;
        s.cached = 0;
        s.samples = 0;
        let rates = [
            33, 40, 32, 38, 56, 61, 57, 50, 48, 46, 33, 34, 40, 45, 49, 62, 59, 48, 53, 60, 49, 52,
            55, 39, 35, 38, 48, 27, 52, 61, 58, 46, 41, 38, 42, 45, 61, 58, 49, 38, 45, 52,
        ];
        if s.last_at > 0 {
            for (i, v) in rates.into_iter().enumerate() {
                let task = match i {
                    5..=9 | 35 => 1,
                    18..=21 | 39 => 2,
                    _ => 0,
                };
                let input = 4500 + ((i * 11521) % 22000) as i64;
                let cached = input * (88 + (i % 11) as i64) / 100;
                let output = v * (3 + (i % 5) as i64);
                s.samples += 1;
                s.input += input;
                s.cached += cached;
                s.output += output;
                d.record(Request {
                    number: i + 1,
                    task,
                    turn: Some(1 + i / 4),
                    model: if task == 0 { "gpt-5.5" } else { "gpt-5.4-mini" }.into(),
                    end: 1735697700000 + i as i64 * 12000,
                    ms: Some(output * 1000 / v),
                    decode: Some(v as f64 * 1.28),
                    input,
                    cached: Some(cached),
                    output,
                    reasoning: Some(output / 3),
                });
            }
        }
        s.cache_input = s.input;
        Panel::fixture(tab, d, s, zh, dark);
        return;
    }
    let mut trend = crate::trend::Trend::default();
    let start = Instant::now();
    let now = start + Duration::from_millis(23500 + ms);
    if s.live > 0. {
        let samples = [
            31., 32., 34., 33., 39., 42., 40., 46., 49., 47., 46., 44., 43., 45., 46., 44., 44.,
            48., 51., 52., 50., 48., 47., 48., 48., 47., 45., 43., 44., 42., 41., 42., 46., 49.,
            51., 51., 48., 48., 49., 50., 49., 48., 50., 52., 54., 53., 52., 52.3,
        ];
        let updates = [51.2, 48.1, 47.5, 49.3, 50.7, 53.3, 54.0, 52.3];
        let scale = s.live / 52.3;
        let count = (ms / 500).min(updates.len() as u64) as usize;
        for (i, speed) in samples
            .into_iter()
            .chain(updates.into_iter().take(count))
            .enumerate()
        {
            s.live = speed * scale;
            trend.observe(&s, start + Duration::from_millis(i as u64 * 500), false);
        }
    }
    platform::trend(&trend.frame(now, reduced));
    let mut v = View::new(&s, zh);
    if s.last_at > 0 {
        v.fields[4] = if v.live { "10:24:39" } else { "10:24:36" }.into();
        v.fields[6] = if zh { "10:24:36 完成" } else { "10:24:36" }.into();
    }
    platform::display(&v, zh);
    platform::icon(&icon(ms, v.live && !reduced));
    platform::fixture(zh, expanded, dark, up);
}
