//! Generate the large synthetic inputs outside the timer. Digests pin the
//! exact bytes of the archived 0.2.1 benchmark without requiring its runtime.
use crate::common::EPOCH;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};

fn record(out: &mut Vec<u8>, ms: i64, kind: &str, payload: Value) {
    let mut timestamp = chrono::DateTime::from_timestamp_millis(EPOCH + ms)
        .unwrap()
        .to_rfc3339_opts(chrono::SecondsFormat::Millis, true);
    timestamp.pop();
    while timestamp.ends_with('0') {
        timestamp.pop();
    }
    if timestamp.ends_with('.') {
        timestamp.pop();
    }
    timestamp.push('Z');
    serde_json::to_writer(
        &mut *out,
        &json!({"payload":payload,"timestamp":timestamp,"type":kind}),
    )
    .unwrap();
    out.push(b'\n');
}
fn usage(out: &mut Vec<u8>, ms: i64, i: i64) {
    record(
        out,
        ms,
        "token_usage_record",
        json!({"response_id":i.to_string(),"thread_token_usage":{"total_tokens":99999999},"turn_id":"t","usage":{"cached_input_tokens":900,"input_tokens":1000,"output_tokens":100,"reasoning_output_tokens":60}}),
    );
}
fn replay(size: usize) -> Vec<u8> {
    let mut out = Vec::new();
    record(
        &mut out,
        0,
        "session_meta",
        json!({"base_instructions":"DO_NOT_RETURN","id":"a","originator":"Codex Desktop","thread_source":"user"}),
    );
    let payload = "x".repeat(size);
    for i in 0..1024 {
        let ms = 3000 * i;
        record(
            &mut out,
            ms,
            "event_msg",
            json!({"turn_id":"t","type":"task_started"}),
        );
        record(
            &mut out,
            ms + 100,
            "response_item",
            json!({"output":payload,"type":"function_call_output"}),
        );
        record(
            &mut out,
            ms + 2100,
            "event_msg",
            json!({"completed_at_ms":EPOCH+ms+2100,"item":{"text":"DO_NOT_RETURN","type":"AgentMessage"},"started_at_ms":EPOCH+ms+600,"turn_id":"t","type":"item_completed"}),
        );
        usage(&mut out, ms + 2200, i);
        record(
            &mut out,
            ms + 2500,
            "event_msg",
            json!({"duration_ms":2500,"time_to_first_token_ms":600,"turn_id":"t","type":"task_complete"}),
        );
    }
    out
}
fn updates() -> Vec<u8> {
    let mut out = Vec::new();
    for i in 1..=4096 {
        record(
            &mut out,
            3000 * i,
            "response_item",
            json!({"type":"function_call_output"}),
        );
        usage(&mut out, 3000 * i + 2000, i);
    }
    out
}
pub fn data(key: &str) -> Vec<u8> {
    let (bytes, expected) = match key {
        "main" => (
            include_bytes!("../data/main.jsonl").to_vec(),
            "d1a0b14e35e7274e6622a2addc316808e64db50e331f98a949f8c1d9d861b639",
        ),
        "child" => (
            include_bytes!("../data/child.jsonl").to_vec(),
            "455c3a23ed0e30ae8646dba3990a4bfd8412e4e9aa104dc8e327b30d41c9a934",
        ),
        "format" => (
            include_bytes!("../data/format.jsonl").to_vec(),
            "7d2d364edc2b3c00e9b2ae6c2dfe187351d22dcfcd830d068a7473e943ce5f46",
        ),
        "updates" => (
            updates(),
            "b5501abf9292f7ba22f19e1f6816c8249989f58499ce901c86b7f9a1f232869f",
        ),
        "replay0" => (
            replay(0),
            "abca670369842d96a45743f70566e4f40dd7db2615f946db261eb6ea84c80d90",
        ),
        "replay8192" => (
            replay(8192),
            "eca3ea33740f15ba60fefc3e6b3e826746d31502957341ee6f69d23338d491d1",
        ),
        _ => panic!("unknown benchmark input {key}"),
    };
    assert_eq!(format!("{:x}", Sha256::digest(&bytes)), expected, "{key}");
    bytes
}
