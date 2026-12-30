//! `lico-host-fs`: safe file I/O, PNG header inspection, folder protection, host settings, settings records, capture temp files, git worktrees, and directory preview.

pub mod capture_files;
pub mod folder_check;
pub mod fsview;
pub mod host_settings;
pub mod picture_head;
pub mod png_head;
pub mod safe_open;
pub mod settings_record;
#[cfg(test)]
#[path = "../../../tests/components/host-fs/unit/test_support.rs"]
mod test_support;
pub mod worktree;
