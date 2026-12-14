//! Tiny trait port for host-owned validation and preview rules used by `ssh_remote`, keeping `lico-ssh` independent of `hostd`.

/// Supplies provider env variable mapping, model/effort syntax rules, and folder preview limits/cleaners from the host.
pub trait HostPort: Send + Sync {
    fn provider_variable(&self, provider: &str) -> Option<&'static str>;
    fn valid_model(&self, text: &str) -> bool;
    fn valid_effort(&self, text: &str) -> bool;
    fn max_entries(&self) -> usize;
    fn max_preview_bytes(&self) -> usize;
    fn is_html_name(&self, name: &str) -> bool;
    fn uses_system_opener(&self, name: &str) -> bool;
    fn decode_utf8_preview<'a>(&self, raw: &'a [u8], truncated: bool) -> Option<&'a str>;
    fn sanitize_preview_text(&self, raw: &str) -> String;
}
