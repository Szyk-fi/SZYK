//! The App Maker's link to a local Ollama: the checklist (and an optional written brief) goes in, the
//! model answers with the AUTO items filled, and ticked items are never touched.
//!
//! Same approach as Max's OrthoPilot client (`orthopilot/ollama.py`): standard library only, one
//! `POST /api/generate` with `stream: false`, temperature 0, and Ollama's `format` field set to a JSON
//! schema, so the model can only answer with the checklist's own fields and enum values, never free
//! text. Anything it still gets wrong (an unknown option, a number out of range) is dropped and that
//! item falls back to the random fill, so a bad answer costs nothing but the wait.
//!
//! Plain HTTP over `std::net::TcpStream`: Ollama listens on localhost without TLS, and pulling an HTTP
//! crate into the device build for one local request is not worth it. Runs on a worker thread
//! (`spawn`); the UI polls the answer, so a slow model never stalls a frame.

use super::spec::{option_index, Spec, DETAILS, ITEMS};
use serde_json::{json, Map, Value};
use std::io::{Read, Write};
use std::net::{TcpStream, ToSocketAddrs};
use std::sync::{Arc, Mutex};
use std::time::Duration;

pub const DEFAULT_HOST: &str = "http://127.0.0.1:11434";
pub const DEFAULT_MODEL: &str = "qwen2.5-coder:7b";

/// Where Ollama is and which model to use: `ROVE_OLLAMA_HOST` / `ROVE_OLLAMA_MODEL`, else the defaults.
#[derive(Clone, Debug)]
pub struct Endpoint {
    pub host: String,
    pub model: String,
}

impl Endpoint {
    pub fn from_env() -> Self {
        Self {
            host: std::env::var("ROVE_OLLAMA_HOST").unwrap_or_else(|_| DEFAULT_HOST.into()),
            model: std::env::var("ROVE_OLLAMA_MODEL").unwrap_or_else(|_| DEFAULT_MODEL.into()),
        }
    }
}

/// The JSON schema the model must answer in: one enum per checklist item, a bounded number per detail.
pub fn schema() -> Value {
    let mut props = Map::new();
    let mut required = vec![json!("name")];
    props.insert("name".into(), json!({"type": "string", "maxLength": 24}));
    for item in ITEMS.iter() {
        props.insert(item.key.into(), json!({"type": "string", "enum": item.options}));
        required.push(json!(item.key));
    }
    for d in DETAILS.iter() {
        props.insert(d.key.into(), json!({"type": "number", "minimum": d.min, "maximum": d.max}));
        required.push(json!(d.key));
    }
    json!({"type": "object", "properties": props, "required": required})
}

/// What the model is told: the job, every field with its meaning and choices, what the player fixed,
/// and the brief. `knowledge` is room for skill notes (later work); empty today.
pub fn prompt(spec: &Spec, brief: &str, knowledge: &str) -> (String, String) {
    let system = "You design instruments for ROVE, a handheld groovebox with 16 pads. You fill in a checklist that a \
        generator turns into a real synthesizer patch. Answer only with the JSON object the schema asks for. \
        Keep every FIXED value exactly as given. Choose the other values so the whole instrument fits the brief \
        and the fixed values; prefer choices that suit each other (a bass wants Mono or Glide pads, a drone a Hold envelope)."
        .to_string();
    let mut p = String::from("Checklist fields:\n");
    p.push_str("- name: a short, original instrument name (at most 24 letters)\n");
    for item in ITEMS.iter() {
        p.push_str(&format!("- {}: {} (one of: {})\n", item.key, item.doc, item.options.join(", ")));
    }
    for d in DETAILS.iter() {
        p.push_str(&format!("- {}: {} {}..{} {}\n", d.key, d.label.to_lowercase(), d.min, d.max, d.unit));
    }
    p.push_str("\nFIXED by the player:\n");
    let mut any = false;
    if let Some(n) = &spec.name {
        p.push_str(&format!("- name: {n}\n"));
        any = true;
    }
    for (i, item) in ITEMS.iter().enumerate() {
        if let Some(c) = spec.choice[i] {
            p.push_str(&format!("- {}: {}\n", item.key, item.options[c]));
            any = true;
        }
    }
    for (i, d) in DETAILS.iter().enumerate() {
        if let Some(v) = spec.detail[i] {
            p.push_str(&format!("- {}: {v}\n", d.key));
            any = true;
        }
    }
    if !any {
        p.push_str("(nothing: everything is yours to choose)\n");
    }
    let brief = brief.trim();
    p.push_str(&format!("\nBrief: {}\n", if brief.is_empty() { "none; surprise the player with something coherent and playable" } else { brief }));
    if !knowledge.trim().is_empty() {
        p.push_str(&format!("\nNotes to draw on:\n{}\n", knowledge.trim()));
    }
    (system, p)
}

/// The model's answer laid over the checklist: only AUTO items take a value, and only a valid one.
/// Returns the merged checklist and how many items the model filled.
pub fn merge(spec: &Spec, answer: &Value) -> (Spec, usize) {
    let mut out = spec.clone();
    let mut filled = 0;
    if out.name.is_none() {
        if let Some(n) = answer.get("name").and_then(Value::as_str) {
            let n = super::spec::clean_name(n);
            if !n.is_empty() {
                out.name = Some(n);
                filled += 1;
            }
        }
    }
    for (i, item) in ITEMS.iter().enumerate() {
        if out.choice[i].is_none() {
            if let Some(c) = answer.get(item.key).and_then(Value::as_str).and_then(|v| option_index(i, v)) {
                out.choice[i] = Some(c);
                filled += 1;
            }
        }
    }
    for (i, d) in DETAILS.iter().enumerate() {
        if out.detail[i].is_none() {
            if let Some(v) = answer.get(d.key).and_then(Value::as_f64) {
                let v = v as f32;
                if v.is_finite() && v >= d.min && v <= d.max {
                    out.detail[i] = Some(v);
                    filled += 1;
                }
            }
        }
    }
    (out, filled)
}

/// One request to `/api/generate`, the way OrthoPilot's `generate_json` makes it.
pub fn generate_json(ep: &Endpoint, system: &str, prompt: &str, format: &Value) -> Result<Value, String> {
    let body = json!({
        "model": ep.model,
        "system": system,
        "prompt": prompt,
        "stream": false,
        "format": format,
        "keep_alive": "10m",
        "options": {"temperature": 0, "num_ctx": 8192},
    });
    let reply = post(&ep.host, "/api/generate", &body.to_string())?;
    let v: Value = serde_json::from_str(&reply).map_err(|e| format!("Ollama sent something that is not JSON: {e}"))?;
    if let Some(err) = v.get("error").and_then(Value::as_str) {
        return Err(format!("Ollama: {err}"));
    }
    let text = v.get("response").and_then(Value::as_str).ok_or("Ollama's reply has no response field")?;
    serde_json::from_str(text).map_err(|_| format!("the model returned invalid JSON: {}", text.chars().take(120).collect::<String>()))
}

fn split_host(host: &str) -> Result<(String, String), String> {
    let h = host.trim().trim_end_matches('/');
    let h = h.strip_prefix("http://").ok_or_else(|| format!("only plain http:// hosts are supported, not {h}"))?;
    let (hostport, base) = match h.find('/') {
        Some(i) => (&h[..i], &h[i..]),
        None => (h, ""),
    };
    let hostport = if hostport.contains(':') { hostport.to_string() } else { format!("{hostport}:80") };
    Ok((hostport, base.to_string()))
}

/// HTTP/1.1 POST, `Connection: close`, read to the end. Handles a chunked reply as well as a sized one.
fn post(host: &str, path: &str, body: &str) -> Result<String, String> {
    let (hostport, base) = split_host(host)?;
    let addr = hostport.to_socket_addrs().map_err(|e| format!("cannot resolve {hostport}: {e}"))?.next().ok_or("no address")?;
    let mut s = TcpStream::connect_timeout(&addr, Duration::from_secs(2)).map_err(|e| format!("cannot reach Ollama at {host}: {e}"))?;
    // A 7B model on a Mac mini answers in seconds to a minute; give it room before calling it stuck.
    s.set_read_timeout(Some(Duration::from_secs(300))).ok();
    s.set_write_timeout(Some(Duration::from_secs(10))).ok();
    let req = format!("POST {base}{path} HTTP/1.1\r\nHost: {hostport}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}", body.len());
    s.write_all(req.as_bytes()).map_err(|e| format!("sending to Ollama: {e}"))?;
    let mut raw = Vec::new();
    s.read_to_end(&mut raw).map_err(|e| format!("reading Ollama's reply: {e}"))?;
    let text = String::from_utf8_lossy(&raw);
    let (head, rest) = text.split_once("\r\n\r\n").ok_or("Ollama's reply has no HTTP header")?;
    let status: u16 = head.split_whitespace().nth(1).and_then(|c| c.parse().ok()).unwrap_or(0);
    let chunked = head.lines().any(|l| l.to_ascii_lowercase().starts_with("transfer-encoding:") && l.to_ascii_lowercase().contains("chunked"));
    let body = if chunked { dechunk(rest) } else { rest.to_string() };
    if !(200..300).contains(&status) {
        return Err(format!("Ollama answered HTTP {status}: {}", body.chars().take(200).collect::<String>()));
    }
    Ok(body)
}

fn dechunk(mut s: &str) -> String {
    let mut out = String::new();
    while let Some((size, rest)) = s.split_once("\r\n") {
        let n = usize::from_str_radix(size.split(';').next().unwrap_or("").trim(), 16).unwrap_or(0);
        if n == 0 || rest.len() < n {
            break;
        }
        out.push_str(&rest[..n]);
        s = rest[n..].trim_start_matches("\r\n");
    }
    out
}

/// A request in flight. `poll` hands the merged checklist back once, when the worker is done.
pub struct Job {
    slot: Arc<Mutex<Option<Result<(Spec, usize), String>>>>,
}

impl Job {
    pub fn spawn(ep: Endpoint, spec: Spec, brief: String, knowledge: String) -> Job {
        let slot = Arc::new(Mutex::new(None));
        let out = Arc::clone(&slot);
        std::thread::Builder::new()
            .name("app-maker-ollama".into())
            .spawn(move || {
                let (system, user) = prompt(&spec, &brief, &knowledge);
                let res = generate_json(&ep, &system, &user, &schema()).map(|answer| merge(&spec, &answer));
                if let Ok(mut s) = out.lock() {
                    *s = Some(res);
                }
            })
            .ok();
        Job { slot }
    }
    pub fn poll(&self) -> Option<Result<(Spec, usize), String>> {
        self.slot.try_lock().ok().and_then(|mut s| s.take())
    }
}

#[cfg(test)]
mod tests {
    use super::super::spec::{ENGINE, MOOD, TYPE};
    use super::*;
    use std::net::TcpListener;

    /// A one-shot stand-in for Ollama on a free local port: records the request, sends `reply`.
    fn fake_ollama(reply: String, chunked: bool) -> (String, std::thread::JoinHandle<String>) {
        let l = TcpListener::bind("127.0.0.1:0").unwrap();
        let host = format!("http://{}", l.local_addr().unwrap());
        let h = std::thread::spawn(move || {
            let (mut c, _) = l.accept().unwrap();
            c.set_read_timeout(Some(Duration::from_secs(5))).ok();
            let mut req = Vec::new();
            let mut buf = [0u8; 8192];
            loop {
                let n = c.read(&mut buf).unwrap_or(0);
                if n == 0 {
                    break;
                }
                req.extend_from_slice(&buf[..n]);
                let t = String::from_utf8_lossy(&req);
                if let Some((head, body)) = t.split_once("\r\n\r\n") {
                    let len: usize = head.lines().find_map(|l| l.strip_prefix("Content-Length: ")).and_then(|v| v.trim().parse().ok()).unwrap_or(0);
                    if body.len() >= len {
                        break;
                    }
                }
            }
            let resp = if chunked {
                let half = reply.len() / 2;
                format!("HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\n\r\n{:x}\r\n{}\r\n{:x}\r\n{}\r\n0\r\n\r\n", half, &reply[..half], reply.len() - half, &reply[half..])
            } else {
                format!("HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\n\r\n{reply}", reply.len())
            };
            c.write_all(resp.as_bytes()).unwrap();
            String::from_utf8_lossy(&req).to_string()
        });
        (host, h)
    }

    fn answer() -> Value {
        json!({"name": "Fog Choir", "mood": "Eerie", "type": "Pad", "engine": "Wavetable", "table": "Vocal", "plaits": "chord",
               "filter": "Band-pass", "character": "Clean", "movement": "Drift", "modfx": "Chorus", "space": "Cloud",
               "pads": "Poly", "envelope": "Swell", "scale": "Phrygian", "root": "D", "controls": "Standard", "visual": "Spectrum",
               "morph": "Subtle", "brightness": 0.3, "resonance": 0.4, "attack": 1.2, "release": 3.0, "space_amount": 0.5,
               "movement_depth": 0.4, "movement_rate": 0.1, "drive": 0.0, "voices": 6, "glide": 0.0})
    }

    /// The request is the OrthoPilot shape (model, schema in `format`, no streaming, temperature 0), and
    /// the answer fills only the AUTO items.
    #[test]
    fn the_model_fills_only_what_the_player_left_on_auto() {
        let reply = json!({"model": DEFAULT_MODEL, "response": answer().to_string(), "done": true}).to_string();
        for chunked in [false, true] {
            let (host, server) = fake_ollama(reply.clone(), chunked);
            let mut spec = Spec::default();
            spec.choice[TYPE] = Some(1); // the player fixed Bass
            let ep = Endpoint { host, model: DEFAULT_MODEL.into() };
            let (system, user) = prompt(&spec, "a haunted foghorn", "");
            let got = generate_json(&ep, &system, &user, &schema()).unwrap();
            let (merged, filled) = merge(&spec, &got);
            let req = server.join().unwrap();
            let body: Value = serde_json::from_str(req.split_once("\r\n\r\n").unwrap().1).unwrap();
            assert_eq!(body["model"], DEFAULT_MODEL);
            assert_eq!(body["stream"], false);
            assert_eq!(body["options"]["temperature"], 0);
            assert_eq!(body["format"]["properties"]["engine"]["enum"][3], "Wavetable");
            assert!(body["prompt"].as_str().unwrap().contains("- type: Bass"), "fixed items are stated");
            assert!(body["prompt"].as_str().unwrap().contains("haunted foghorn"));
            assert_eq!(merged.choice[TYPE], Some(1), "a ticked item is never overwritten");
            assert_eq!(merged.choice[MOOD], option_index(MOOD, "Eerie"));
            assert_eq!(merged.choice[ENGINE], option_index(ENGINE, "Wavetable"));
            assert_eq!(merged.name.as_deref(), Some("Fog Choir"));
            assert_eq!(filled, 1 + ITEMS.len() - 1 + DETAILS.len());
        }
    }

    /// A model that strays (an option that does not exist, a number out of range) loses only that item.
    #[test]
    fn a_bad_value_falls_back_to_random() {
        let mut a = answer();
        a["engine"] = json!("Theremin");
        a["attack"] = json!(99.0);
        let (merged, _) = merge(&Spec::default(), &a);
        assert_eq!(merged.choice[ENGINE], None);
        assert_eq!(merged.detail[2], None);
        assert!(merged.choice[MOOD].is_some());
    }

    /// The skills tool (tools/app_maker_skills/skills.py) votes in this schema's own options, read from a
    /// committed copy so it runs without Rust. Regenerate: PORTAMAX_WRITE_SKILLS_SCHEMA=1 cargo test --lib skills_schema
    #[test]
    fn the_skills_schema_copy_is_current() {
        let path = concat!(env!("CARGO_MANIFEST_DIR"), "/tools/app_maker_skills/checklist_schema.json");
        let want = serde_json::to_string_pretty(&schema()).unwrap() + "\n";
        if std::env::var_os("PORTAMAX_WRITE_SKILLS_SCHEMA").is_some() {
            std::fs::write(path, &want).unwrap();
        }
        let have = std::fs::read_to_string(path).unwrap_or_default();
        assert!(have == want, "{path} is stale: run PORTAMAX_WRITE_SKILLS_SCHEMA=1 cargo test --lib skills_schema");
    }

    #[test]
    fn ollama_off_is_a_plain_error_not_a_hang() {
        // Port 9 on localhost: nothing listens there on a dev machine or CI.
        let ep = Endpoint { host: "http://127.0.0.1:9".into(), model: DEFAULT_MODEL.into() };
        let err = generate_json(&ep, "", "", &schema()).unwrap_err();
        assert!(err.contains("cannot reach"), "{err}");
        assert!(split_host("https://x").is_err());
    }
}
