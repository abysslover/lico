//! Host-owned `lico_calls::CallsHost` adapter wiring `notify`, `folders`, `claude_home`, and `pasted` into `lico-calls`.

use std::path::PathBuf;

use lico_calls::CallsHost;
use lico_core::core::{Reply, Shared};
use lico_core::program::Picture;

pub(crate) struct HostCalls;

impl CallsHost for HostCalls {
    fn on_approval_needed(&self, shared: &Shared, session_id: &str, name: Option<&str>, cwd: Option<&str>) {
        crate::notify::on_approval_needed(shared, session_id, name, cwd);
    }

    fn talk_allowed(&self, shared: &Shared) -> bool {
        crate::notify::talk_allowed(shared)
    }

    fn rename_session(&self, shared: &Shared, session: &str, name: &str) -> Reply {
        crate::folders::rename(shared, session, name)
    }

    fn claude_home(&self, shared: &Shared, account: Option<&str>) -> Option<PathBuf> {
        crate::claude_home::home_of(shared, account, &crate::chats_port::HostAccountsPort)
    }

    fn pasted_take(&self, shared: &Shared, attachment: Option<&str>, supported: bool) -> Result<Option<Picture>, &'static str> {
        crate::pasted::take(shared, attachment, supported)
    }

    fn pasted_echo(&self, text: &str, picture: Option<&Picture>) -> String {
        crate::pasted::echo(text, picture)
    }

    fn pasted_echo_many(&self, text: &str, pictures: &[Picture]) -> String {
        crate::pasted::echo_many(text, pictures)
    }

    fn resolve_image_tokens(&self, shared: &Shared, session: &str, text: &str) -> lico_calls::ResolvedImages {
        crate::image_store::resolve_for_input(shared, session, text)
    }
}
