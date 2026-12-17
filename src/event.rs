//! Borrow strings only for the lifetime of a line. Serde skips message text,
//! command arguments and tool output without materializing their contents.
use chrono::{DateTime, Utc};
use serde::Deserialize;
use std::borrow::Cow;

#[derive(Deserialize, Default, Clone, Copy)]
pub struct Counts {
    pub input_tokens: Option<i64>,
    pub output_tokens: Option<i64>,
    pub cached_input_tokens: Option<i64>,
    pub reasoning_output_tokens: Option<i64>,
    pub cache_write_input_tokens: Option<i64>,
    pub total_tokens: Option<i64>,
}
#[derive(Deserialize)]
pub struct Info {
    pub total_token_usage: Option<Counts>,
    pub last_token_usage: Option<Counts>,
}
// Codex omits some optional string fields and emits explicit nulls for others.
#[derive(Deserialize)]
#[serde(transparent)]
struct Text<'a>(#[serde(borrow)] Cow<'a, str>);
fn text_or_empty<'de, D: serde::Deserializer<'de>>(
    deserializer: D,
) -> Result<Cow<'de, str>, D::Error> {
    Ok(Option::<Text<'de>>::deserialize(deserializer)?.map_or(Cow::Borrowed(""), |s| s.0))
}
#[derive(Deserialize)]
pub struct Item<'a> {
    #[serde(borrow, default, deserialize_with = "text_or_empty")]
    pub r#type: Cow<'a, str>,
}
#[derive(Deserialize)]
pub struct Event<'a> {
    pub timestamp: DateTime<Utc>,
    pub ordinal: Option<i64>,
    #[serde(borrow, default, deserialize_with = "text_or_empty")]
    pub r#type: Cow<'a, str>,
    #[serde(borrow)]
    pub payload: Payload<'a>,
}
#[derive(Deserialize, Default)]
#[serde(default)]
pub struct Payload<'a> {
    #[serde(borrow, default, deserialize_with = "text_or_empty")]
    pub r#type: Cow<'a, str>,
    #[serde(borrow, deserialize_with = "text_or_empty")]
    pub role: Cow<'a, str>,
    #[serde(borrow, deserialize_with = "text_or_empty")]
    pub recipient: Cow<'a, str>,
    #[serde(borrow, deserialize_with = "text_or_empty")]
    pub model: Cow<'a, str>,
    #[serde(borrow, deserialize_with = "text_or_empty")]
    pub thread_id: Cow<'a, str>,
    #[serde(borrow, deserialize_with = "text_or_empty")]
    pub turn_id: Cow<'a, str>,
    #[serde(borrow, deserialize_with = "text_or_empty")]
    pub response_id: Cow<'a, str>,
    pub usage: Option<Counts>,
    pub info: Option<Info>,
    pub turn_token_usage: Option<Counts>,
    pub duration_ms: Option<i64>,
    pub time_to_first_token_ms: Option<i64>,
    pub started_at_ms: Option<i64>,
    pub completed_at_ms: Option<i64>,
    #[serde(borrow)]
    pub item: Option<Item<'a>>,
}
#[derive(Deserialize)]
pub struct Header {
    pub timestamp: DateTime<Utc>,
    pub r#type: String,
    pub payload: Metadata,
}
#[derive(Deserialize)]
pub struct Metadata {
    pub id: String,
    pub agent_path: Option<String>,
    pub subagent_history_start_ordinal: Option<i64>,
}
