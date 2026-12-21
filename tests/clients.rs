#[allow(dead_code)]
mod common;
use common::{A, Fixture};
use serde_json::{Value, json};
use std::{
    fs,
    io::Write,
    process::{Command, Stdio},
};

const B: &str = "bbbbbbbb-1111-2222-3333-444444444444";
const URI: &str = "ui://speedbar/statusline";

fn client(args: &[&str], requests: &str) -> Vec<Value> {
    let log = include_str!("data/main.jsonl");
    let fixture = Fixture::new(log.as_bytes());
    fs::write(
        fixture.path.with_file_name("rollout-b.jsonl"),
        log.replace(A, B)
            .replace("\"output_tokens\":100", "\"output_tokens\":300"),
    )
    .unwrap();
    let mut child = Command::new(env!("CARGO_BIN_EXE_speedbar"))
        .args(args)
        .env("CODEX_HOME", fixture.home())
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    child
        .stdin
        .take()
        .unwrap()
        .write_all(requests.as_bytes())
        .unwrap();
    let out = child.wait_with_output().unwrap();
    assert!(out.status.success());
    let text = String::from_utf8(out.stdout).unwrap();
    for sensitive in [A, B, "DO_NOT_RETURN", "rollout-", "secret-title"] {
        assert!(!text.contains(sensitive));
    }
    text.lines()
        .map(|line| serde_json::from_str(line).unwrap())
        .collect()
}

#[test]
fn editor_pipe_is_independent_of_desktop_and_clears_missing_selection() {
    let replies = client(
        &["--editor-stdio", "zh"],
        &format!("{B}\n{A}\nunknown\n{B}\n"),
    );
    assert_eq!(replies[0]["output"], "300");
    assert_eq!(replies[1]["output"], "100");
    assert!(replies[2].is_null());
    assert_eq!(replies[0], replies[3]);
}

#[test]
fn cli_resource_uses_the_displayed_id_on_every_read() {
    let init = json!({"jsonrpc":"2.0","id":0,"method":"initialize","params":{"protocolVersion":"2025-06-18","clientInfo":{},"capabilities":{}}});
    let mut requests = format!("{init}\n");
    for (idx, id) in [B, A, "", B].iter().enumerate() {
        let r = json!({"jsonrpc":"2.0","id":idx+1,"method":"resources/read","params":{"uri":URI,
            "_meta":{"com.openai/codex-statusline-state":{"thread":{"id":id,"name":"secret-title"}}}}});
        requests.push_str(&format!("{r}\n"));
    }
    let replies = client(&[], &requests);
    let text = |i: usize| {
        replies[i]["result"]["contents"][0]["text"]
            .as_str()
            .unwrap()
    };
    assert!(text(1).contains("1.3K tokens") && text(1).contains("90.0%"));
    assert!(text(2).contains("1.1K tokens"));
    assert_eq!(text(3), "null");
    assert_eq!(text(1), text(4));
}

#[test]
fn new_cli_thread_uses_its_own_snapshot_until_indexed() {
    let init = json!({"jsonrpc":"2.0","id":0,"method":"initialize","params":{"protocolVersion":"2025-06-18","clientInfo":{},"capabilities":{}}});
    let state = json!({"thread":{"id":common::CHILD, "usage":{"total":{
        "total_input_tokens":400,"output_tokens":12,"cache_read_input_tokens":100
    }}}});
    let read = json!({"jsonrpc":"2.0","id":1,"method":"resources/read","params":{"uri":URI,
       "_meta":{"com.openai/codex-statusline-state":state}}});
    let replies = client(&[], &format!("{init}\n{read}\n"));
    let text = replies[1]["result"]["contents"][0]["text"]
        .as_str()
        .unwrap();
    assert!(text.contains("412 tokens") && text.contains("25.0%") && !text.contains("tok/s"));
}
