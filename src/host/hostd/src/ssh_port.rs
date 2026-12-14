//! Host-owned `lico_ssh::policy::HostPort` adapter for remote SSH helpers.

pub(crate) struct RemoteHostPort;

impl lico_ssh::policy::HostPort for RemoteHostPort {
    fn provider_variable(&self, provider: &str) -> Option<&'static str> {
        crate::accounts::provider_variable(provider)
    }

    fn valid_model(&self, text: &str) -> bool {
        crate::settings_record::valid_model(text)
    }

    fn valid_effort(&self, text: &str) -> bool {
        crate::settings_record::valid_effort(text)
    }

    fn max_entries(&self) -> usize {
        crate::fsview::MAX_ENTRIES
    }

    fn max_preview_bytes(&self) -> usize {
        crate::fsview::MAX_PREVIEW_BYTES
    }

    fn is_html_name(&self, name: &str) -> bool {
        crate::fsview::is_html_name(name)
    }

    fn uses_system_opener(&self, name: &str) -> bool {
        crate::fsview::uses_system_opener(name)
    }

    fn decode_utf8_preview<'a>(&self, raw: &'a [u8], truncated: bool) -> Option<&'a str> {
        crate::fsview::decode_utf8_preview(raw, truncated)
    }

    fn sanitize_preview_text(&self, raw: &str) -> String {
        crate::fsview::sanitize_preview_text(raw)
    }
}
