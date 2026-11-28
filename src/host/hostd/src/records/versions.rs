//! The versions of the programs whose records were measured (`M25-P20`, `doc/provider_records_survey.md`). A record of any other version is refused by name, never guessed: adding one is a
//! line here after `lico records check` has read the conversations that carry it. The lists are of what was seen on this machine on 2026-11-28; the survey counted every record's first and
//! last 64 lines and `lico records check` reads every line.

/// Claude Code: `version` of a `user` or `assistant` line (24 strings, `2.1.231` to `2.1.332`).
pub const CLAUDE: [&str; 24] = [
    "2.1.231", "2.1.232", "2.1.241", "2.1.296", "2.1.309", "2.1.310", "2.1.311", "2.1.312", "2.1.314", "2.1.316", "2.1.317", "2.1.318", "2.1.319", "2.1.321", "2.1.322", "2.1.323", "2.1.325", "2.1.326",
    "2.1.327", "2.1.328", "2.1.329", "2.1.330", "2.1.331", "2.1.332",
];

/// Codex: `payload.cli_version` of a `session_meta` line (28 distinct strings, `0.151.0` to `0.172.0`, two of them pre-release builds).
pub const CODEX: [&str; 28] = [
    "0.151.0", "0.151.0-alpha.7.2", "0.152.0", "0.152.1", "0.153.1", "0.153.2", "0.153.3", "0.153.4", "0.154.0", "0.155.0", "0.155.0-alpha.2.6", "0.156.0", "0.157.1", "0.159.0", "0.159.3", "0.160.0",
    "0.160.1", "0.161.0", "0.162.0", "0.162.1", "0.163.0", "0.164.0", "0.165.0", "0.166.0", "0.167.0", "0.167.1", "0.169.0", "0.172.0",
];

/// agy has no version string in its store: its layout is the version. `user_version` of the header and the text that made the table of steps were the same in every store looked at.
pub const AGY_USER_VERSION: u32 = 1;
pub const AGY_STEPS: &str = "CREATE TABLE `steps` (`idx` integer,`step_type` integer NOT NULL DEFAULT 0,`status` integer NOT NULL DEFAULT 0,`has_subtrajectory` numeric NOT NULL DEFAULT false,`metadata` blob,`error_details` blob,`permissions` blob,`task_details` blob,`render_info` blob,`step_payload` blob,`step_format` integer NOT NULL DEFAULT 0,PRIMARY KEY (`idx`))";

/// Whether `version` is one measured for `program` (`claude`, `codex`).
pub fn known(program: &str, version: &str) -> bool {
    match program {
        "claude" => CLAUDE.contains(&version),
        "codex" => CODEX.contains(&version),
        _ => false,
    }
}
