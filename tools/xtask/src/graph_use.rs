//! The `use` trees of the module graph (split from `graph.rs` for its size): a tree read as leaves.

/// A `use` tree as leaves: (segments, alias, glob).
pub fn parse_use(body: &str) -> Vec<(Vec<String>, Option<String>, bool)> {
    fn split_top(s: &str) -> Vec<String> {
        let (mut parts, mut depth, mut cur) = (Vec::new(), 0i32, String::new());
        for ch in s.chars() {
            if ch == '{' {
                depth += 1;
            } else if ch == '}' {
                depth -= 1;
            }
            if ch == ',' && depth == 0 {
                parts.push(std::mem::take(&mut cur));
            } else {
                cur.push(ch);
            }
        }
        parts.push(cur);
        parts
    }
    fn rec(prefix: &[String], body: &str, out: &mut Vec<(Vec<String>, Option<String>, bool)>) {
        for part in split_top(body.trim()) {
            let part = part.trim();
            if part.is_empty() {
                continue;
            }
            if let Some(brace) = part.find('{') {
                if part.ends_with('}') {
                    let head: Vec<String> = part[..brace].split("::").map(|x| x.trim().to_string()).filter(|x| !x.is_empty()).collect();
                    let mut pre = prefix.to_vec();
                    pre.extend(head);
                    rec(&pre, &part[brace + 1..part.len() - 1], out);
                    continue;
                }
            }
            let (path_text, alias) = match part.rsplit_once(" as ") {
                Some((p, a)) => (p.trim(), Some(a.trim().to_string())),
                None => (part, None),
            };
            let mut segs: Vec<String> = path_text.split("::").map(|x| x.trim().to_string()).filter(|x| !x.is_empty()).collect();
            let glob = segs.last().is_some_and(|l| l == "*");
            if glob {
                segs.pop();
            }
            if segs.last().is_some_and(|l| l == "self") {
                segs.pop();
            }
            let mut full = prefix.to_vec();
            full.extend(segs);
            out.push((full, alias, glob));
        }
    }
    let mut out = Vec::new();
    rec(&[], body, &mut out);
    out
}
