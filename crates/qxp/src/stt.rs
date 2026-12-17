//! Speech to text through an OpenAI-compatible server the user sets up,
//! usually their own (SPEC.md §7), as the web client does (`web/src/stt.js`):
//! `GET /v1/models` and `POST /v1/audio/transcriptions`. Per device.

use qxp_cli::{Res, err};
use std::time::Duration;

/// Local models can be slow.
const TIMEOUT: Duration = Duration::from_secs(120);

#[derive(Clone, Debug, PartialEq)]
pub struct Server {
    pub url: String,
    /// Sent as a bearer token if not empty.
    pub key: String,
    pub model: String,
}

/// The base URL: HTTPS unless given (HTTP for localhost), no trailing
/// slash, `/v1` added if missing.
pub fn base(url: &str) -> Res<String> {
    let mut u = url.trim().trim_end_matches('/').to_string();
    if !u.contains("://") {
        let host = u.split([':', '/']).next().unwrap_or_default();
        u = format!("{}://{u}", if matches!(host, "localhost" | "127.0.0.1") { "http" } else { "https" });
    }
    if !(u.starts_with("http://") || u.starts_with("https://")) || u.split("://").nth(1).is_none_or(str::is_empty) {
        return Err("That server address is not valid.".into());
    }
    let versioned = u.rsplit('/').next().is_some_and(|last| last.len() > 1 && last.starts_with('v') && last[1..].chars().all(|c| c.is_ascii_digit()));
    Ok(if versioned { u } else { format!("{u}/v1") })
}

fn agent() -> ureq::Agent {
    ureq::Agent::config_builder().http_status_as_error(false).timeout_global(Some(TIMEOUT)).build().into()
}

/// The answer as JSON, or a readable error.
fn answer(res: Result<ureq::http::Response<ureq::Body>, ureq::Error>, host: &str) -> Res<serde_json::Value> {
    let mut res = res.map_err(|e| format!("Can't reach the transcription server at {host}: {e}"))?;
    let status = res.status().as_u16();
    let body = res.body_mut().read_to_string().map_err(err)?;
    if !(200..300).contains(&status) {
        let said: String = serde_json::from_str::<serde_json::Value>(&body)
            .ok()
            .and_then(|j| j.pointer("/error/message").or_else(|| j.get("detail")).or_else(|| j.get("message")).and_then(|v| v.as_str()).map(str::to_string))
            .unwrap_or(body)
            .split_whitespace()
            .collect::<Vec<_>>()
            .join(" ")
            .chars()
            .take(200)
            .collect();
        return Err(format!("The transcription server answered {status}{}", if said.is_empty() { ".".into() } else { format!(": {said}") }));
    }
    serde_json::from_str(&body).map_err(|_| "The transcription server's answer is not JSON.".into())
}

fn host(url: &str) -> String {
    url.split("://").nth(1).and_then(|r| r.split('/').next()).unwrap_or(url).to_string()
}

/// The server's model IDs, sorted.
pub fn models(url: &str, key: &str) -> Res<Vec<String>> {
    let base = base(url)?;
    let mut req = agent().get(format!("{base}/models"));
    if !key.is_empty() {
        req = req.header("authorization", format!("Bearer {key}"));
    }
    let body = answer(req.call(), &host(&base))?;
    let data = body.get("data").and_then(|d| d.as_array()).ok_or("The transcription server's answer has no model list.")?;
    let mut ids: Vec<String> = data.iter().filter_map(|m| m.get("id")?.as_str().map(str::to_string)).collect();
    ids.sort();
    Ok(ids)
}

/// File extensions servers use to tell the format.
fn extension(media_type: &str) -> &'static str {
    match media_type.split(';').next().unwrap_or_default() {
        "audio/ogg" => "ogg",
        "audio/mp4" | "audio/x-m4a" => "m4a",
        "audio/mpeg" => "mp3",
        "audio/aac" => "aac",
        "audio/wav" => "wav",
        _ => "webm",
    }
}

/// The text spoken in `audio`, trimmed.
pub fn transcribe(s: &Server, audio: &[u8], media_type: &str) -> Res<String> {
    let base = base(&s.url)?;
    let boundary = format!("qxp{:016x}", qxp_cli::now_ms());
    let mut body = Vec::with_capacity(audio.len() + 512);
    let part = |name: &str, extra: &str| format!("--{boundary}\r\nContent-Disposition: form-data; name=\"{name}\"{extra}\r\n");
    body.extend(part("file", &format!("; filename=\"audio.{}\"\r\nContent-Type: {media_type}", extension(media_type))).as_bytes());
    body.extend(b"\r\n");
    body.extend(audio);
    body.extend(b"\r\n");
    body.extend(part("model", "").as_bytes());
    body.extend(format!("\r\n{}\r\n--{boundary}--\r\n", s.model).as_bytes());
    let mut req = agent().post(format!("{base}/audio/transcriptions")).header("content-type", format!("multipart/form-data; boundary={boundary}"));
    if !s.key.is_empty() {
        req = req.header("authorization", format!("Bearer {}", s.key));
    }
    let answer = answer(req.send(&body[..]), &host(&base))?;
    let text = answer.get("text").and_then(|t| t.as_str()).ok_or("The transcription server's answer has no text.")?;
    Ok(text.trim().to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn base_urls() {
        assert_eq!(base("llm.example.ts.net").unwrap(), "https://llm.example.ts.net/v1");
        assert_eq!(base("localhost:8000/").unwrap(), "http://localhost:8000/v1");
        assert_eq!(base("http://box:9000/v2").unwrap(), "http://box:9000/v2");
        assert!(base("ftp://x").is_err());
    }
}
