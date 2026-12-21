//! Only the statusline resource can return aggregated metrics.
use crate::{VERSION, status};
use serde_json::{Value, json};
use speedbar::Monitor;
use std::io::{self, BufRead, Read, Write};
use std::path::Path;

const MAX_FRAME: u64 = 2 << 20;
struct Server {
    monitor: Monitor,
    initialized: bool,
    started: bool,
}
impl Server {
    fn request(&mut self, bytes: &[u8], start: &mut impl FnMut()) -> Option<Value> {
        let Ok(r) = serde_json::from_slice::<Value>(bytes) else {
            return Some(error(Value::Null, -32700, "Invalid JSON"));
        };
        let id = r.get("id");
        let method = r["method"].as_str().unwrap_or_default();
        if r["jsonrpc"] != "2.0" || method.is_empty() {
            return Some(error(
                id.cloned().unwrap_or_default(),
                -32600,
                "Invalid request",
            ));
        }
        let Some(id) = id else {
            if self.initialized && !self.started && method == "notifications/initialized" {
                self.started = true;
                start();
            }
            return None;
        };
        let result = match method {
            "ping" => json!({}),
            "initialize" => {
                let params = &r["params"];
                let version = params["protocolVersion"].as_str().unwrap_or_default();
                if version.is_empty()
                    || !params["clientInfo"].is_object()
                    || !params["capabilities"].is_object()
                {
                    return Some(error(id.clone(), -32602, "Invalid parameters"));
                }
                let version = match version {
                    "2024-11-05" | "2025-03-26" | "2025-06-18" | "2025-11-25" => version,
                    _ => "2025-11-25",
                };
                self.initialized = true;
                json!({"protocolVersion":version,"capabilities":{"tools":{},"resources":{}},"serverInfo":{"name":"codex-speedbar","version":VERSION}})
            }
            _ if !self.initialized => return Some(error(id.clone(), -32000, "Not initialized")),
            "tools/list" => json!({"tools":[status::descriptor()]}),
            "tools/call" if r["params"]["name"] == "speedbar_statusline" => {
                json!({"content":[{"type":"text","text":"Select Codex Speedbar in /statusline."}]})
            }
            "resources/list" => {
                json!({"resources":[{"name":"Speedbar","uri":status::URI,"mimeType":"application/json"}]})
            }
            "resources/read" => {
                if r["params"]["uri"] != status::URI {
                    return Some(error(id.clone(), -32002, "Unknown resource"));
                }
                let tree = status::footer(&mut self.monitor, &r["params"]["_meta"]);
                json!({"contents":[{"uri":status::URI,"mimeType":"application/json","text":tree.to_string()}]})
            }
            "resources/templates/list" => json!({"resourceTemplates":[]}),
            _ => return Some(error(id.clone(), -32601, "Unknown method")),
        };
        Some(json!({"jsonrpc":"2.0","id":id,"result":result}))
    }
}
fn error(id: Value, code: i32, message: &str) -> Value {
    json!({"jsonrpc":"2.0","id":id,"error":{"code":code,"message":message}})
}
pub fn serve(
    mut input: impl BufRead,
    mut out: impl Write,
    home: &Path,
    mut start: impl FnMut(),
) -> io::Result<()> {
    let mut server = Server {
        monitor: Monitor::new(home),
        initialized: false,
        started: false,
    };
    let mut line = Vec::new();
    loop {
        line.clear();
        let n = input
            .by_ref()
            .take(MAX_FRAME + 1)
            .read_until(b'\n', &mut line)?;
        if n == 0 || n as u64 > MAX_FRAME {
            return Ok(());
        }
        if let Some(reply) = server.request(&line, &mut start) {
            writeln!(out, "{reply}")?;
            out.flush()?;
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn initialization_is_idempotent_and_advertises_the_footer() {
        let hello = json!({"method":"initialize","id":1,"jsonrpc":"2.0","params":{"clientInfo":{},"capabilities":{},"protocolVersion":"2025-06-18"}});
        let init = json!({"jsonrpc":"2.0","method":"notifications/initialized"});
        let list = json!({"jsonrpc":"2.0","id":2,"method":"tools/list"});
        let requests = format!("{init}\n{list}\n{hello}\n{init}\n{init}\n{list}\nbroken\n");
        let mut calls = 0;
        let mut out = vec![];
        serve(requests.as_bytes(), &mut out, Path::new(""), || calls += 1).unwrap();
        assert_eq!(calls, 1);
        let replies: Vec<Value> = serde_json::Deserializer::from_slice(&out)
            .into_iter()
            .map(Result::unwrap)
            .collect();
        assert_eq!(replies.len(), 4);
        assert_eq!(replies[0]["error"]["code"], -32000);
        assert_eq!(
            replies[2]["result"]["tools"][0]["_meta"]["openai/ui"]["entrypoints"][0],
            json!({"type":"statusline", "resourceUri":status::URI})
        );
        assert_eq!(replies[3]["error"]["code"], -32700);
    }
}
