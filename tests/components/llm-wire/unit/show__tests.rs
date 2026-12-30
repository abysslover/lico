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
