//! The host's door to the ssh component: the `lico_ssh::policy::HostPort` adapter of the remote helpers, and what the socket and the HTTP surface ask of
//! another computer. The two surfaces name the component nowhere else, so a change of it selects the tests of the area `ssh` (the sessions, accounts and
//! folders over ssh) and not the tests of every operation of the surfaces (M29-P16).

pub(crate) use lico_ssh::ssh::{ssh_check, ssh_hosts, valid_ssh_host};
pub(crate) use lico_ssh::ssh_remote::{folder_git, folder_list, folder_read};
pub(crate) use lico_ssh::ssh_kept_find; // the word search of the chats kept there (`ipc/find_words_there.rs`, M30-P03)
pub(crate) use lico_ssh::ssh_record::valid_record_name;
#[cfg(test)]
pub(crate) use lico_ssh::testing::stand_in;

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
