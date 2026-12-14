//! Ollama's `/api/show` and OpenAI's `/v1/models`: what a model says about itself. Both facts are `None` when the server does not say; nothing is guessed.

use serde_json::{json, Value};

use crate::types::Encoded;

/// The facts the host asks for: the model's context size in tokens, and whether it can call tools.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Show {
    pub context_tokens: Option<u64>,
    pub tools: Option<bool>,
}

/// The request for a model's facts.
pub fn show_request(model: &str) -> Encoded {
    Encoded { path: "/api/show", body: serde_json::to_vec(&json!({"model": model})).unwrap_or_default() }
}

/// The reply: the `*.context_length` of `model_info`, and whether `capabilities` lists `tools`.
pub fn read_show(body: &[u8]) -> Show {
    let Ok(v) = serde_json::from_slice::<Value>(body) else { return Show::default() };
    let context_tokens = v["model_info"].as_object().and_then(|m| m.iter().find(|(k, n)| k.ends_with(".context_length") && n.is_u64()).and_then(|(_, n)| n.as_u64()));
    let tools = v["capabilities"].as_array().map(|c| c.iter().any(|x| x.as_str() == Some("tools")));
    Show { context_tokens, tools }
}

/// Extracts context window and tool support metadata for `model` from an OpenAI `GET /v1/models` response.
pub fn read_openai_models(body: &[u8], model: &str) -> Show {
    let Ok(v) = serde_json::from_slice::<Value>(body) else { return Show::default() };
    let Some(entry) = v["data"].as_array().and_then(|list| list.iter().find(|m| m["id"].as_str() == Some(model))) else {
        return Show::default();
    };
    let context_tokens = [
        entry["capabilities"]["limits"]["context_window"].as_u64(),
        entry["context_length"].as_u64(),
        entry["max_model_len"].as_u64(),
        entry["max_context_length"].as_u64(),
    ]
    .into_iter()
    .flatten()
    .find(|n| *n > 0);
    let tools = entry["capabilities"]["limits"]["tools"].as_bool();
    Show { context_tokens, tools }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_openai_models_metadata_for_matching_model_only() {
        let body = br#"{"object":"list","data":[
            {"id":"other","context_length":4096},
            {"id":"qwen","context_length":262144,"capabilities":{"limits":{"context_window":262144,"tools":true}}},
            {"id":"vllm-m","max_model_len":32768,"capabilities":{"limits":{"tools":false}}},
            {"id":"old-m","max_context_length":16384},
            {"id":"zero-m","context_length":0}
        ]}"#;
        assert_eq!(read_openai_models(body, "qwen"), Show { context_tokens: Some(262_144), tools: Some(true) });
        assert_eq!(read_openai_models(body, "vllm-m"), Show { context_tokens: Some(32_768), tools: Some(false) });
        assert_eq!(read_openai_models(body, "old-m"), Show { context_tokens: Some(16_384), tools: None });
        assert_eq!(read_openai_models(body, "zero-m"), Show::default());
        assert_eq!(read_openai_models(body, "missing"), Show::default());
        assert_eq!(read_openai_models(b"{bad json", "qwen"), Show::default());
    }
}
