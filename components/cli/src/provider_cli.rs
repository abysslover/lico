//! Command-line request builders for `lico provider install|status|cancel` (`M34-P09`).

use serde_json::{json, Value};

fn valid_provider(name: &str) -> bool {
    matches!(name, "claude" | "codex" | "agy")
}

/// Builds the socket request JSON for `lico provider ...`, or `Err` on invalid usage.
pub fn request(args: &[&str]) -> Result<Value, &'static str> {
    match args {
        ["install", p] if valid_provider(p) => Ok(json!({"op": "provider.install", "provider": p})),
        ["status"] => Ok(json!({"op": "provider.install.status"})),
        ["status", p] if valid_provider(p) => Ok(json!({"op": "provider.install.status", "provider": p})),
        ["cancel", p] if valid_provider(p) => Ok(json!({"op": "provider.install.cancel", "provider": p})),
        _ => Err("usage"),
    }
}
