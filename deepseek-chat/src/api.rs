//! Dual-protocol API client for DeepSeek (`deepseek-ai/chat-demo`):
//! - OpenAI-compatible (`/v1/chat/completions` with `reasoning_content` for DeepThink/R1)
//! - Anthropic-compatible (`/anthropic/v1/messages` with `thinking` blocks)
//! - Local Ollama (`/api/chat`)

use serde_json::{Value, json};

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum ApiProtocol {
    DeepSeekOpenAi,
    DeepSeekAnthropic,
    Ollama,
}

impl ApiProtocol {
    pub fn label(self) -> &'static str {
        match self {
            Self::DeepSeekOpenAi => "DeepSeek / OpenAI (/v1/chat/completions)",
            Self::DeepSeekAnthropic => "DeepSeek Anthropic (/anthropic/v1/messages)",
            Self::Ollama => "Ollama (/api/chat)",
        }
    }

    pub fn next(self) -> Self {
        match self {
            Self::DeepSeekOpenAi => Self::DeepSeekAnthropic,
            Self::DeepSeekAnthropic => Self::Ollama,
            Self::Ollama => Self::DeepSeekOpenAi,
        }
    }
}

pub struct ChatTurn {
    pub is_user: bool,
    pub text: String,
    pub image_base64: Option<String>,
    pub image_mime: Option<String>,
}

pub struct BuiltRequest {
    pub url: String,
    pub headers: Vec<(String, String)>,
    pub body: Vec<u8>,
}

pub struct ParsedReply {
    pub thinking: Option<String>,
    pub content: String,
}

pub fn build_chat_request(
    protocol: ApiProtocol,
    base_url: &str,
    api_key: &str,
    model: &str,
    deep_think: bool,
    turns: &[ChatTurn],
) -> BuiltRequest {
    let base = base_url.trim_end_matches('/');
    let effective_model = if deep_think && model == "deepseek-chat" {
        "deepseek-reasoner"
    } else {
        model
    };

    match protocol {
        ApiProtocol::DeepSeekOpenAi => {
            let url = if base.ends_with("/v1") {
                format!("{base}/chat/completions")
            } else {
                format!("{base}/v1/chat/completions")
            };
            let messages: Vec<Value> = turns
                .iter()
                .map(|t| {
                    let role = if t.is_user { "user" } else { "assistant" };
                    if let (true, Some(b64), Some(mime)) =
                        (t.is_user, t.image_base64.as_ref(), t.image_mime.as_ref())
                    {
                        json!({
                            "role": role,
                            "content": [
                                { "type": "text", "text": t.text },
                                { "type": "image_url", "image_url": { "url": format!("data:{mime};base64,{b64}") } }
                            ]
                        })
                    } else {
                        json!({ "role": role, "content": t.text })
                    }
                })
                .collect();

            let payload = json!({
                "model": effective_model,
                "messages": messages,
                "stream": false
            });
            let mut headers = vec![("Content-Type".to_string(), "application/json".to_string())];
            if !api_key.trim().is_empty() {
                headers.push((
                    "Authorization".to_string(),
                    format!("Bearer {}", api_key.trim()),
                ));
            }
            BuiltRequest {
                url,
                headers,
                body: serde_json::to_vec(&payload).unwrap_or_default(),
            }
        },
        ApiProtocol::DeepSeekAnthropic => {
            let url = if base.ends_with("/anthropic") {
                format!("{base}/v1/messages")
            } else {
                format!("{base}/anthropic/v1/messages")
            };
            let messages: Vec<Value> = turns
                .iter()
                .map(|t| {
                    let role = if t.is_user { "user" } else { "assistant" };
                    json!({ "role": role, "content": t.text })
                })
                .collect();
            let mut payload = json!({
                "model": effective_model,
                "max_tokens": 4096,
                "messages": messages,
                "stream": false
            });
            if deep_think {
                payload["thinking"] = json!({ "type": "enabled", "budget_tokens": 2048 });
            }
            let mut headers = vec![
                ("Content-Type".to_string(), "application/json".to_string()),
                ("anthropic-version".to_string(), "2023-06-01".to_string()),
            ];
            if !api_key.trim().is_empty() {
                headers.push(("x-api-key".to_string(), api_key.trim().to_string()));
            }
            BuiltRequest {
                url,
                headers,
                body: serde_json::to_vec(&payload).unwrap_or_default(),
            }
        },
        ApiProtocol::Ollama => {
            let url = format!("{base}/api/chat");
            let messages: Vec<Value> = turns
                .iter()
                .map(|t| {
                    let role = if t.is_user { "user" } else { "assistant" };
                    let mut obj = json!({ "role": role, "content": t.text });
                    if let (true, Some(b64)) = (t.is_user, t.image_base64.as_ref()) {
                        obj["images"] = json!([b64]);
                    }
                    obj
                })
                .collect();
            let payload = json!({
                "model": model,
                "messages": messages,
                "stream": false
            });
            BuiltRequest {
                url,
                headers: vec![("Content-Type".to_string(), "application/json".to_string())],
                body: serde_json::to_vec(&payload).unwrap_or_default(),
            }
        },
    }
}

pub fn parse_chat_response(protocol: ApiProtocol, body: &[u8]) -> Result<ParsedReply, String> {
    let val: Value =
        serde_json::from_slice(body).map_err(|e| format!("Invalid JSON response: {e}"))?;

    if let Some(err) = val.get("error") {
        let msg = err
            .get("message")
            .and_then(Value::as_str)
            .or_else(|| err.as_str())
            .unwrap_or("API error");
        return Err(msg.to_string());
    }

    match protocol {
        ApiProtocol::DeepSeekOpenAi => {
            let msg = val
                .pointer("/choices/0/message")
                .ok_or_else(|| "Missing choices[0].message".to_string())?;
            let thinking = msg
                .get("reasoning_content")
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(str::to_string);
            let content = msg
                .get("content")
                .and_then(Value::as_str)
                .unwrap_or_default()
                .to_string();
            Ok(ParsedReply { thinking, content })
        },
        ApiProtocol::DeepSeekAnthropic => {
            let blocks = val
                .get("content")
                .and_then(Value::as_array)
                .ok_or_else(|| "Missing content blocks".to_string())?;
            let mut thinking = String::new();
            let mut content = String::new();
            for block in blocks {
                match block.get("type").and_then(Value::as_str) {
                    Some("thinking") => {
                        if let Some(t) = block.get("thinking").and_then(Value::as_str) {
                            if !thinking.is_empty() {
                                thinking.push('\n');
                            }
                            thinking.push_str(t);
                        }
                    },
                    Some("text") => {
                        if let Some(t) = block.get("text").and_then(Value::as_str) {
                            content.push_str(t);
                        }
                    },
                    _ => {},
                }
            }
            Ok(ParsedReply {
                thinking: (!thinking.trim().is_empty()).then_some(thinking),
                content,
            })
        },
        ApiProtocol::Ollama => {
            let content = val
                .pointer("/message/content")
                .and_then(Value::as_str)
                .unwrap_or_default()
                .to_string();
            let thinking = val
                .pointer("/message/thinking")
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(str::to_string);
            Ok(ParsedReply { thinking, content })
        },
    }
}
