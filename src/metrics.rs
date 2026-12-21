use crate::event::{Counts, Event, Info, Payload};
use crate::requests::{Details, Request};
use sha2::{Digest, Sha256};
use std::collections::{HashSet, VecDeque};
use std::sync::Arc;

type Key = [u8; 32];
fn key(s: &str) -> Key {
    Sha256::digest(s).into()
}
fn valid(n: i64) -> bool {
    (0..=1_000_000_000_000).contains(&n)
}

#[derive(Default, Debug, Clone, Copy, PartialEq)]
pub struct Rate {
    pub output: i64,
    pub ms: i64,
    pub samples: i64,
}
impl Rate {
    pub fn value(&self) -> Option<f64> {
        (self.output > 0 && self.ms > 0).then(|| 1000. * self.output as f64 / self.ms as f64)
    }
    fn add(&mut self, r: Self) {
        self.output += r.output;
        self.ms += r.ms;
        self.samples += r.samples;
    }
}
#[derive(Default, Debug, Clone, Copy, PartialEq)]
pub struct Completed {
    pub at: i64,
    pub input: Option<i64>,
    pub output: Option<i64>,
    pub cached: Option<i64>,
    pub cache_input: Option<i64>,
    pub tps: Option<f64>,
    pub request: Option<f64>,
    pub decode: Option<f64>,
    pub requests: Rate,
    pub partial_cache: bool,
    pub duration: Option<i64>,
    pub first: Option<i64>,
}
#[derive(Default, Debug, Clone, Copy, PartialEq)]
pub struct History {
    pub completed: i64,
    pub latencies: i64,
    pub first: i64,
    pub timed: Rate,
    pub requests: Rate,
    pub decodes: Rate,
}
/// Only aggregate data crosses the worker/UI boundary.
#[derive(Default, Debug, Clone, Copy, PartialEq)]
pub struct Snapshot {
    pub input: i64,
    pub output: i64,
    pub cached: i64,
    pub samples: usize,
    pub cache_unknown: bool,
    pub cache_input: i64,
    pub live: f64,
    pub estimated: bool,
    pub history_only: bool,
    pub generating: bool,
    pub last: Option<f64>,
    pub last_at: i64,
    pub previous: Completed,
    pub history: History,
    pub partial: bool,
    pub unavailable: bool,
    pub catching_up: bool,
    pub no_selection: bool,
}
impl Snapshot {
    pub fn unavailable() -> Self {
        Self {
            unavailable: true,
            ..Self::default()
        }
    }
    pub fn unselected() -> Self {
        Self {
            no_selection: true,
            ..Self::default()
        }
    }
}
#[derive(Default)]
pub(crate) struct Totals {
    pub snapshot: Snapshot,
    seen: HashSet<Key>,
    pub details: Arc<Details>,
    children: usize,
}

#[derive(Default)]
struct Round {
    id: String,
    number: Option<usize>,
    started: bool,
    incomplete: bool,
    unknown: bool,
    input: i64,
    output: i64,
    cached: i64,
    cache_input: i64,
    reported: Counts,
    request: Option<f64>,
    decode: Option<f64>,
    requests: Rate,
    decodes: Rate,
}
impl Round {
    fn count(&self, reported: Option<i64>, observed: i64) -> Option<i64> {
        match reported {
            Some(n) => (valid(n) && n >= observed).then_some(n),
            None => (self.started && !self.incomplete).then_some(observed),
        }
    }
}
#[derive(Default)]
struct Window {
    first: i64,
    last: i64,
    reasoning: bool,
    message: bool,
    invalid: bool,
}
impl Window {
    fn observe(&mut self, p: &Payload<'_>, at: i64, pending: i64) {
        let Some(item) = &p.item else { return };
        let kind = item.r#type.as_ref();
        if !matches!(kind, "Reasoning" | "AgentMessage") {
            return;
        }
        let (from, to) = (p.started_at_ms.unwrap_or(0), p.completed_at_ms.unwrap_or(0));
        if from <= 0 || from < pending || to <= from || to > at || from < self.last {
            self.invalid = true;
            return;
        }
        if self.first == 0 {
            self.first = from;
        }
        self.last = to;
        self.message = kind == "AgentMessage";
        self.reasoning |= kind == "Reasoning";
    }
    fn sample(&self, reason: Option<i64>, output: i64, start: i64, end: i64) -> Option<Rate> {
        if self.invalid
            || !self.message
            || self.first < start
            || self.last > end
            || self.last - self.first < 1000
            || reason.is_some_and(|n| !valid(n) || n > output || n > 0 && !self.reasoning)
        {
            return None;
        }
        Some(Rate {
            output,
            ms: self.last - self.first,
            samples: 1,
        })
    }
}
struct Reference {
    model: Key,
    end: i64,
    rate: Rate,
}
#[derive(Default)]
pub(crate) struct Stream {
    thread: Key,
    model: Key,
    created: i64,
    ordinal: i64,
    agent: String,
    root: bool,
    task: Option<usize>,
    turns: usize,
    model_name: Arc<str>,
    modern: bool,
    previous: Option<Counts>,
    round: Round,
    pending: i64,
    in_flight: i64,
    last_line: i64,
    recent: VecDeque<Reference>,
    streaming: bool,
    window: Window,
}
impl Stream {
    pub fn new(id: &str, root: bool, created: i64, ordinal: i64, agent: String) -> Self {
        Self {
            thread: key(id),
            root,
            created,
            ordinal,
            agent,
            ..Self::default()
        }
    }
    fn set_model(&mut self, name: &str) {
        if name.is_empty() || name == self.model_name.as_ref() {
            return;
        }
        self.model = key(name);
        // Keep short model slugs only. Do not pass arbitrary log text into UI or spreadsheets.
        self.model_name = if name.len() <= 64
            && name.as_bytes()[0].is_ascii_alphanumeric()
            && name
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b"-._:/+".contains(&b))
        {
            Arc::from(name)
        } else {
            Arc::default()
        };
    }
    fn input(&mut self, at: i64) {
        if !self.streaming {
            self.window = Window::default();
            self.pending = at;
            self.in_flight = at;
        }
    }
    fn retry(&mut self, at: i64) {
        self.window = Window::default();
        self.pending = at;
        self.in_flight = 0;
        self.streaming = false;
    }
    pub fn gap(&mut self, a: &mut Totals) {
        a.snapshot.partial = true;
        self.round.incomplete = true;
        self.round.reported = Counts::default();
        self.round.request = None;
        self.round.decode = None;
        self.retry(0);
    }
    pub fn ingest(&mut self, line: &[u8], a: &mut Totals) {
        let Ok(e) = serde_json::from_slice::<Event>(line) else {
            return self.gap(a);
        };
        let at = e.timestamp.timestamp_millis();
        let p = e.payload;
        if at < self.created - 2000
            || e.ordinal.is_some_and(|n| n < self.ordinal)
            || !p.thread_id.is_empty() && key(&p.thread_id.to_ascii_lowercase()) != self.thread
        {
            return;
        }
        self.last_line = at;
        let kind = p.r#type.as_ref();
        match e.r#type.as_ref() {
            "turn_context" if !p.model.is_empty() => self.set_model(&p.model),
            "response_item" => {
                if kind.ends_with("_output")
                    || kind == "message"
                        && matches!(p.role.as_ref(), "user" | "developer" | "system")
                {
                    self.input(at);
                } else if kind == "agent_message" && p.recipient == self.agent && !self.streaming {
                    self.pending = at;
                } else if kind == "reasoning"
                    || kind.ends_with("_call")
                    || kind == "message" && p.role == "assistant"
                {
                    self.window.invalid |= kind.ends_with("_call");
                    self.streaming = true;
                    self.in_flight = if self.pending == 0 { at } else { self.pending };
                }
            }
            "event_msg" => {
                if kind != "task_started"
                    && !p.turn_id.is_empty()
                    && !self.round.id.is_empty()
                    && p.turn_id != self.round.id
                {
                    return;
                }
                match kind {
                    "item_completed" => self.window.observe(&p, at, self.pending),
                    "task_started" => {
                        if !self.round.started || p.turn_id != self.round.id {
                            self.turns += 1;
                            self.round = Round {
                                number: Some(self.turns),
                                id: p.turn_id.into_owned(),
                                started: true,
                                ..Round::default()
                            };
                            self.streaming = false;
                        }
                        self.input(at);
                    }
                    "user_message" => self.input(at),
                    "stream_error" => self.retry(at),
                    "task_complete" | "turn_aborted" => self.finish(a, &p, at),
                    "token_count" => {
                        if !self.modern
                            && let Some(info) = &p.info
                        {
                            self.legacy(a, &p, at, info);
                        } else if self.streaming || self.window.first != 0 {
                            self.retry(at);
                        }
                    }
                    _ => (),
                }
            }
            "token_usage_record" => {
                self.modern = true;
                if p.response_id.len() > 512 {
                    return self.gap(a);
                }
                let id = if p.response_id.is_empty() {
                    self.usage_id(b"modern", at)
                } else {
                    key(&p.response_id)
                };
                self.record(a, &p, at, id, p.usage.unwrap_or_default());
            }
            _ => (),
        }
    }
    fn usage_id(&self, kind: &[u8], n: i64) -> Key {
        Sha256::new()
            .chain_update(kind)
            .chain_update(self.thread)
            .chain_update(n.to_le_bytes())
            .finalize()
            .into()
    }
    fn legacy(&mut self, a: &mut Totals, p: &Payload<'_>, at: i64, info: &Info) {
        let Some(total) = info
            .total_token_usage
            .filter(|v| v.total_tokens.is_some_and(valid))
        else {
            return self.gap(a);
        };
        let mut counts = info.last_token_usage;
        if let Some(prev) = self.previous.replace(total) {
            if total.total_tokens == prev.total_tokens {
                if self.streaming || self.window.first != 0 {
                    self.retry(at);
                }
                return;
            }
            let mut reset = total.total_tokens < prev.total_tokens;
            let mut diff = |current: Option<i64>, old: Option<i64>| {
                let delta = current.filter(|&n| valid(n))? - old.filter(|&n| valid(n))?;
                reset |= delta < 0;
                Some(delta)
            };
            let delta = Counts {
                input_tokens: diff(total.input_tokens, prev.input_tokens),
                output_tokens: diff(total.output_tokens, prev.output_tokens),
                cached_input_tokens: diff(total.cached_input_tokens, prev.cached_input_tokens),
                reasoning_output_tokens: diff(
                    total.reasoning_output_tokens,
                    prev.reasoning_output_tokens,
                ),
                ..Counts::default()
            };
            diff(
                total.cache_write_input_tokens,
                prev.cache_write_input_tokens,
            );
            if !reset && delta.input_tokens.is_some() && delta.output_tokens.is_some() {
                counts = Some(delta);
            }
        } else if counts.is_none() {
            counts = Some(total);
        }
        self.record(
            a,
            p,
            at,
            self.usage_id(b"legacy", at),
            counts.unwrap_or_default(),
        );
    }
    fn record(&mut self, a: &mut Totals, p: &Payload<'_>, end: i64, id: Key, c: Counts) {
        let (Some(input), Some(output)) = (
            c.input_tokens.filter(|&n| valid(n)),
            c.output_tokens.filter(|&n| valid(n)),
        ) else {
            if !a.seen.contains(&id) {
                self.gap(a);
            }
            return;
        };
        if !a.seen.insert(id) {
            return;
        }
        let window = std::mem::take(&mut self.window);
        let mut start = self.pending;
        self.pending = end;
        self.in_flight = 0;
        self.streaming = false;
        if !p.turn_id.is_empty() && !self.round.id.is_empty() && p.turn_id != self.round.id {
            self.round = Round::default();
            start = 0;
        }
        self.set_model(&p.model);
        let task = *self.task.get_or_insert_with(|| {
            if self.root {
                0
            } else {
                a.children += 1;
                a.children
            }
        });
        let r = &mut self.round;
        if r.number.is_none() && !p.turn_id.is_empty() {
            self.turns += 1;
            r.number = Some(self.turns);
        }
        if r.id.is_empty() {
            r.id.push_str(&p.turn_id);
        }
        r.input += input;
        r.output += output;
        r.reported = p.turn_token_usage.unwrap_or_default();
        let s = &mut a.snapshot;
        s.input += input;
        s.output += output;
        s.samples += 1;
        let cached = c.cached_input_tokens.filter(|&n| valid(n) && n <= input);
        if let Some(cache) = cached {
            s.cache_input += input;
            r.cache_input += input;
            s.cached += cache;
            r.cached += cache;
        } else {
            s.cache_unknown = true;
            r.unknown = true;
        }
        let ms = (start > 0 && end > start && end - start <= 900000).then_some(end - start);
        let decode = ms
            .filter(|_| output > 0)
            .and_then(|_| window.sample(c.reasoning_output_tokens, output, start, end));
        Arc::make_mut(&mut a.details).record(Request {
            number: s.samples,
            task,
            turn: r.number,
            model: Arc::clone(&self.model_name),
            end,
            ms,
            decode: decode.and_then(|d| d.value()),
            input,
            cached,
            output,
            reasoning: c
                .reasoning_output_tokens
                .filter(|&n| valid(n) && n <= output),
        });
        if !self.root {
            return;
        }
        r.request = None;
        r.decode = None;
        s.last = None;
        s.last_at = 0;
        let Some(ms) = ms.filter(|_| output > 0) else {
            return;
        };
        let rate = Rate {
            output,
            ms,
            samples: 1,
        };
        r.requests.add(rate);
        if rate.ms >= 500 {
            if self.recent.len() == 10 {
                self.recent.pop_front();
            }
            self.recent.push_back(Reference {
                model: self.model,
                end,
                rate,
            });
        }
        s.last = rate.value();
        s.last_at = end;
        r.request = s.last;
        if let Some(sample) = decode {
            r.decodes.add(sample);
            r.decode = sample.value();
        }
    }
    fn finish(&mut self, a: &mut Totals, p: &Payload<'_>, at: i64) {
        let r = std::mem::take(&mut self.round);
        self.retry(0);
        if !self.root || p.r#type != "task_complete" || r.output == 0 {
            return;
        }
        let s = &mut a.snapshot;
        let mut last = Completed {
            at,
            request: r.request,
            decode: r.decode,
            requests: r.requests,
            input: r.count(r.reported.input_tokens, r.input),
            output: r.count(r.reported.output_tokens, r.output),
            ..Completed::default()
        };
        if !r.unknown || r.reported.cached_input_tokens.is_some() {
            last.cached = r.count(r.reported.cached_input_tokens, r.cached);
        }
        last.cache_input = last.input;
        if last.cached.is_none()
            || last.input.is_none()
            || last.cached > last.input
            || r.reported.cached_input_tokens.is_none() && last.input != Some(r.cache_input)
        {
            last.cached = Some(r.cached);
            last.cache_input = Some(r.cache_input);
            last.partial_cache = true;
        }
        let h = &mut s.history;
        h.completed += 1;
        h.requests.add(r.requests);
        h.decodes.add(r.decodes);
        last.duration = p.duration_ms.filter(|&n| n > 0);
        if let (Some(ms), Some(output)) = (last.duration, last.output) {
            last.tps = Some(output as f64 * 1000. / ms as f64);
            h.timed.output += output;
            h.timed.ms = h.timed.ms.saturating_add(ms);
            if s.last.is_none() {
                s.last_at = at;
            }
        }
        last.first = p
            .time_to_first_token_ms
            .filter(|&n| n >= 0 && last.duration.is_none_or(|d| n <= d));
        if let Some(first) = last.first {
            h.first = h.first.saturating_add(first);
            h.latencies += 1;
        }
        s.previous = last;
    }
    fn projected(&self, now: i64) -> Option<f64> {
        if now <= self.in_flight {
            return None;
        }
        let elapsed = (now - self.in_flight) as f64;
        let mut history = Rate::default();
        let (mut output, mut duration) = (0., 0.);
        for r in &self.recent {
            if r.model == self.model && r.end <= self.in_flight && r.end >= now - 600000 {
                history.add(r.rate);
                // A still-running request is less like samples that finished
                // much earlier. Fade their influence continuously as it ages.
                let ms = r.rate.ms as f64;
                let weight = 1. / (1. + (elapsed / ms).powi(2));
                output += r.rate.output as f64 * weight;
                duration += ms * weight;
            }
        }
        let baseline = history.value()?;
        if history.samples == 1 {
            return Some(baseline);
        }
        let reference = 1000. * output / duration;
        let measured = self.round.requests;
        let Some(rate) = measured.value() else {
            return Some(reference);
        };
        // Start at the settled turn average, then give the pending request
        // more influence. A long turn should not pin the live display.
        let anchor_ms = measured.ms.min(history.ms / history.samples) as f64;
        Some(rate + (reference - rate) * elapsed / (anchor_ms + elapsed))
    }
    pub fn live(&self, mut s: Snapshot, now: i64) -> Snapshot {
        if s.catching_up || now - self.last_line > 300000 {
            return s;
        }
        if self.in_flight > 0 && (0..=900000).contains(&(now - self.in_flight)) {
            s.generating = true;
            if let Some(rate) = self.projected(now) {
                s.live = rate;
                s.estimated = true;
                s.history_only = self.round.requests.samples == 0;
                return s;
            }
        }
        s.live = self.round.requests.value().unwrap_or_default();
        s
    }
}
/// Replay event lines after a validated session header, with no filesystem I/O.
pub fn replay(lines: &[u8], now: i64) -> Snapshot {
    let mut a = Totals::default();
    let mut stream = Stream::new("a", true, 0, 0, "/root".into());
    let mut start = 0;
    for end in memchr::memchr_iter(b'\n', lines) {
        stream.ingest(&lines[start..=end], &mut a);
        start = end + 1;
    }
    stream.live(a.snapshot, now)
}
