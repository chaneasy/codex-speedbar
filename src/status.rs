//! Compact views for clients that supply a thread ID on every read. No shared
//! "last active" selection, session titles or conversation text on either pipe.
use serde_json::{Value, json};
use speedbar::{
    Monitor, Snapshot,
    view::{self, View},
};
use std::io::{self, BufRead, Read, Write};

pub const URI: &str = "ui://speedbar/statusline";
const STATE: &str = "com.openai/codex-statusline-state";

pub fn descriptor() -> Value {
    json!({
        "name":"speedbar_statusline", "title":"Codex Speedbar",
        "description":"Status line for the displayed Codex CLI thread.",
        "inputSchema":{"type":"object","properties":{}},
        "_meta":{"openai/ui":{"entrypoints":[{"type":"statusline","resourceUri":URI}]}}
    })
}

fn speed(view: &View) -> String {
    let f = &view.fields;
    if f[1] == "—" {
        return f[0].to_string();
    }
    format!("{} {} tok/s", f[0], f[1])
}

pub fn footer(monitor: &mut Monitor, meta: &Value) -> Value {
    let thread = &meta[STATE]["thread"];
    let Some(id) = thread["id"].as_str() else {
        return Value::Null;
    };
    let s = monitor.poll_thread(id, chrono::Utc::now().timestamp_millis());
    if s.no_selection {
        return Value::Null;
    }
    // New CLI threads can already have an ID before the first log is indexed.
    // Only use the client's own totals in that interval, never a previous read.
    let view = View::new(&s, false);
    let mut items = Vec::new();
    let mut add = |color, text: String| {
        items.push(json!({"type":"text","props":{"color":color},"children":[text]}));
    };
    if s.unavailable {
        let usage = &thread["usage"]["total"];
        let tokens = |key: &str| {
            usage[key]
                .as_i64()
                .filter(|n| (0..=1_000_000_000_000).contains(n))
        };
        let input = tokens("total_input_tokens");
        let output = tokens("output_tokens");
        add("status-state", "Speedbar · Waiting for log".into());
        if let Some((i, o)) = input.zip(output) {
            let cached = tokens("cache_read_input_tokens").filter(|n| *n <= i);
            add(
                "status-usage",
                format!("Cache {}", view::hit(input, cached)),
            );
            add(
                "status-usage",
                format!("{} tokens", view::count(Some(i + o))),
            );
        }
    } else {
        add("status-state", speed(&view));
        if !s.catching_up {
            add("status-usage", format!("Cache {}", view.fields[2]));
            add("status-usage", format!("{} tokens", view.fields[42]));
        }
    }
    json!({"type":"row","props":{"gap":2},"children":items})
}

fn editor_data(s: &Snapshot, zh: bool) -> Value {
    let v = View::new(s, zh);
    let f = &v.fields;
    if s.no_selection || s.unavailable || s.catching_up {
        return json!({"speed":f[0], "detail":f[3]});
    }
    json!({"speed":speed(&v),"hit":f[2],"tokens":f[42],"input":f[40],"output":f[41],
        "turns":s.history.completed,"requests":s.samples,"detail":f[3],"first":f[16],"duration":f[18]})
}

/// One private pipe per active editor. Requests are bare UUIDs, replies are
/// newline-delimited JSON. Never interpret an input as a filesystem path.
pub fn editor(
    mut input: impl BufRead,
    mut out: impl Write,
    mut monitor: Monitor,
    zh: bool,
) -> io::Result<()> {
    let mut buf = String::new();
    loop {
        buf.clear();
        let n = input.by_ref().take(64).read_line(&mut buf)?;
        if n == 0 || !buf.ends_with('\n') {
            return Ok(());
        }
        let id = buf.trim_end();
        let s = monitor.poll_thread(id, chrono::Utc::now().timestamp_millis());
        let result = if s.no_selection {
            Value::Null
        } else {
            editor_data(&s, zh)
        };
        writeln!(out, "{result}")?;
        out.flush()?;
    }
}
