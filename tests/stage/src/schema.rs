//! What the schema that Codex generates of its own protocol says of a message. The part of JSON Schema that this schema uses: `type`, `enum`, `const`, `required`, `properties`, `items`, `$ref`, `allOf`, `oneOf`
//! and `anyOf`. Any other word is passed over, so nothing is refused for a word that is not known here.

use serde_json::Value;

fn is(value: &Value, kind: &str) -> bool {
    match kind {
        "null" => value.is_null(),
        "boolean" => value.is_boolean(),
        "integer" => value.is_i64() || value.is_u64(),
        "number" => value.is_number(),
        "string" => value.is_string(),
        "array" => value.is_array(),
        "object" => value.is_object(),
        _ => true,
    }
}

/// Why `value` is not what `schema` asks for, each with its place; `root` holds the definitions. Empty: it is.
pub fn errors(value: &Value, schema: &Value, root: &Value, at: &str) -> Vec<String> {
    if let Some(name) = schema["$ref"].as_str() {
        let target = &root["definitions"][name.rsplit('/').next().unwrap()];
        return if target.is_null() { vec![format!("{at}: unresolved reference {name}")] } else { errors(value, target, root, at) };
    }
    let mut found: Vec<String> = schema["allOf"].as_array().into_iter().flatten().flat_map(|part| errors(value, part, root, at)).collect();
    for key in ["oneOf", "anyOf"] {
        if schema[key].as_array().is_some_and(|all| all.iter().all(|one| !errors(value, one, root, at).is_empty())) {
            found.push(format!("{at}: matches none of the {key} alternatives"));
        }
    }
    let kinds: Vec<&str> = schema["type"].as_str().into_iter().chain(schema["type"].as_array().into_iter().flatten().filter_map(Value::as_str)).collect();
    if !kinds.is_empty() && !kinds.iter().any(|kind| is(value, kind)) {
        found.push(format!("{at}: expected {kinds:?}"));
        return found;
    }
    if schema["enum"].as_array().is_some_and(|all| !all.contains(value)) || schema.get("const").is_some_and(|only| only != value) {
        found.push(format!("{at}: {value} is not one of {}{}", schema["enum"], schema["const"]));
    }
    if value.is_object() {
        found.extend(schema["required"].as_array().into_iter().flatten().filter_map(Value::as_str).filter(|name| value.get(name).is_none()).map(|name| format!("{at}.{name}: missing")));
        for (name, part) in schema["properties"].as_object().into_iter().flatten() {
            if let Some(given) = value.get(name) {
                found.extend(errors(given, part, root, &format!("{at}.{name}")));
            }
        }
    }
    if let (Some(all), Some(part)) = (value.as_array(), schema.get("items")) {
        found.extend(all.iter().enumerate().flat_map(|(n, one)| errors(one, part, root, &format!("{at}[{n}]"))));
    }
    found
}

/// What is wrong with the parameters of a request to Codex, by the schema of the pinned version. Empty: nothing.
pub fn request_faults(method: &str, params: &Value) -> Vec<String> {
    static ROOT: std::sync::OnceLock<Value> = std::sync::OnceLock::new();
    let root = ROOT.get_or_init(|| serde_json::from_str(include_str!("../../fixtures/codex_app_server/schema/ClientRequest.json")).expect("the schema is JSON"));
    let names = |option: &&Value| {
        let name = &option["properties"]["method"];
        name["const"] == method || name["enum"].as_array().is_some_and(|all| all.iter().any(|one| one == method))
    };
    match root["oneOf"].as_array().unwrap().iter().find(names) {
        Some(option) => errors(params, &option["properties"]["params"], root, "$"),
        None => vec![format!("{method}: Codex has no such request")],
    }
}
