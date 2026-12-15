//! Ollama's `/api/show` and OpenAI's `/v1/models`: what a model says about itself. Both facts are `None` when the server does not say; nothing is guessed.

use serde_json::{json, Value};

use crate::types::Encoded;

/// The facts the host asks for: context size, tool support, vision support, image limit, reasoning efforts, and structured output support.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Show {
    pub context_tokens: Option<u64>,
    pub tools: Option<bool>,
    pub vision: Option<bool>,
    pub max_images: Option<u32>,
    pub reasoning_efforts: Vec<String>,
    pub structured_output: Option<bool>,
}

/// The request for a model's facts.
pub fn show_request(model: &str) -> Encoded {
    Encoded { path: "/api/show", body: serde_json::to_vec(&json!({"model": model})).unwrap_or_default() }
}

/// The reply: the `*.context_length` of `model_info`, and whether `capabilities` lists `tools` / `vision`.
pub fn read_show(body: &[u8]) -> Show {
    let Ok(v) = serde_json::from_slice::<Value>(body) else { return Show::default() };
    let context_tokens = v["model_info"].as_object().and_then(|m| m.iter().find(|(k, n)| k.ends_with(".context_length") && n.is_u64()).and_then(|(_, n)| n.as_u64()));
    let caps = v["capabilities"].as_array();
    let tools = caps.map(|c| c.iter().any(|x| x.as_str() == Some("tools")));
    let vision = caps.map(|c| c.iter().any(|x| x.as_str() == Some("vision")));
    Show { context_tokens, tools, vision, ..Show::default() }
}

/// Extracts context window, tool support, vision capability, image limits, reasoning efforts, and structured output metadata for `model` from an OpenAI `GET /v1/models` response.
pub fn read_openai_models(body: &[u8], model: &str) -> Show {
    let Ok(v) = serde_json::from_slice::<Value>(body) else { return Show::default() };
    let Some(entry) = v["data"].as_array().and_then(|list| list.iter().find(|m| m["id"].as_str() == Some(model))) else {
        return Show::default();
    };
    let caps = &entry["capabilities"];
    let context_tokens = [
        caps["limits"]["context_window"].as_u64(),
        entry["context_length"].as_u64(),
        entry["max_model_len"].as_u64(),
        entry["max_context_length"].as_u64(),
    ]
    .into_iter()
    .flatten()
    .find(|n| *n > 0);
    let tools = caps["limits"]["tools"].as_bool().or_else(|| caps["tools"].as_bool());
    let vision = caps["vision"]
        .as_bool()
        .or_else(|| entry["vision"].as_bool())
        .or_else(|| {
            [
                caps["input_types"].as_array(),
                entry["input_types"].as_array(),
                caps["modalities"]["input"].as_array(),
                entry["modalities"]["input"].as_array(),
            ]
            .into_iter()
            .flatten()
            .next()
            .map(|arr| arr.iter().any(|x| x.as_str() == Some("image")))
        });
    let max_images = caps["limits"]["max_images_per_request"]
        .as_u64()
        .or_else(|| entry["limits"]["max_images_per_request"].as_u64())
        .filter(|n| *n > 0)
        .map(|n| n.clamp(1, 16) as u32);
    let structured_output = caps["structures"].as_bool().or_else(|| entry["structures"].as_bool());
    let reasoning_efforts = caps["reasoning"]["supported_efforts"]
        .as_array()
        .or_else(|| entry["reasoning"]["supported_efforts"].as_array())
        .map(|arr| {
            arr.iter()
                .filter_map(Value::as_str)
                .map(|s| s.trim().to_ascii_lowercase())
                .filter(|s| !s.is_empty() && s.bytes().all(|b| b.is_ascii_lowercase()))
                .collect()
        })
        .unwrap_or_default();
    Show { context_tokens, tools, vision, max_images, reasoning_efforts, structured_output }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_openai_models_metadata_for_matching_model_only() {
        let body = br#"{"object":"list","data":[
            {"id":"other","context_length":4096},
            {"id":"qwen","context_length":262144,"capabilities":{"vision":true,"structures":true,"input_types":["text","image"],"limits":{"context_window":262144,"tools":true,"max_images_per_request":4},"reasoning":{"supported_efforts":["xhigh","high","low","none"]}}},
            {"id":"vllm-m","max_model_len":32768,"capabilities":{"limits":{"tools":false}}},
            {"id":"old-m","max_context_length":16384},
            {"id":"zero-m","context_length":0}
        ]}"#;
        assert_eq!(
            read_openai_models(body, "qwen"),
            Show {
                context_tokens: Some(262_144),
                tools: Some(true),
                vision: Some(true),
                max_images: Some(4),
                reasoning_efforts: vec!["xhigh".into(), "high".into(), "low".into(), "none".into()],
                structured_output: Some(true),
            }
        );
        assert_eq!(read_openai_models(body, "vllm-m"), Show { context_tokens: Some(32_768), tools: Some(false), ..Show::default() });
        assert_eq!(read_openai_models(body, "old-m"), Show { context_tokens: Some(16_384), ..Show::default() });
        assert_eq!(read_openai_models(body, "zero-m"), Show::default());
        assert_eq!(read_openai_models(body, "missing"), Show::default());
        assert_eq!(read_openai_models(b"{bad json", "qwen"), Show::default());
    }
}
