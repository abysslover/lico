//! Architecture guard tests over the real repository (`src/host/` and `components/`), split out of `tools.rs` so edits to `XTASK_READS` run only `--test arch_guards`.

use lico_xtask::{graph, system};
use std::fs;
use std::path::Path;
use std::sync::OnceLock;

static HOST_GRAPH: OnceLock<graph::Graph> = OnceLock::new();
static KERNEL_TEXT: OnceLock<String> = OnceLock::new();

fn host_graph() -> &'static graph::Graph {
    HOST_GRAPH.get_or_init(|| {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../src/host/hostd/src/lib.rs");
        graph::analyse(&root).expect("the program's source is read")
    })
}

/// `M28-P08`: the runner once compiled the tests of the program crate while every entry of the list lives in the host library, so `cargo xtask system` ran no entry. Each entry must name an
/// ignored test function that is declared in the host library, and the runner must compile that library's tests.
#[test]
fn every_system_test_of_the_list_is_an_ignored_test_of_the_host_library_that_the_runner_compiles() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let entries = system::parse(&fs::read_to_string(root.join("tests/system_tests.toml")).unwrap()).unwrap();
    assert!(entries.len() >= 10, "the list holds the ten system tests of M28");
    for e in &entries {
        let parts: Vec<&str> = e.path.split("::").collect();
        assert!(parts.len() == 3 && parts[1] == "system_tests", "{}: a path of the form module::system_tests::function", e.path);
        let source = fs::read_to_string(root.join(format!("tests/host/hostd/unit/{}/system_tests.rs", parts[0]))).unwrap_or_else(|_| panic!("{}: no file of system tests in the host library", e.path));
        let at = source.find(&format!("fn {}(", parts[2])).unwrap_or_else(|| panic!("{}: not declared", e.path));
        assert!(source[..at].rsplit("\n\n").next().unwrap_or("").contains("#[ignore"), "{}: not ignored (it needs the real program)", e.path);
    }
    let main = fs::read_to_string(root.join("tools/xtask/src/main.rs")).unwrap();
    assert!(main.contains(r#""--lib", "-p", "lico-host""#), "the runner compiles the tests of the host library");
    assert!(main.contains(r#"v["target"]["name"] == "lico_host""#), "the runner picks the host library's test binary");
}

/// The biggest cycle of the host's modules and the two-way pairs in its cycles, as `cargo xtask graph` says them: pinned, and they only go down.
/// 15 and 7 since M28-P10-S13 (`call_limits` leaf holds `Window`, card helpers, `takes_part`, `mention_hint`, `refusal`, `MAX_HOPS`, `line_count`, and `lines_word`, so `create`, `history`, `llm`, `computer`, `screentools`, and `pane` name `calls` no more and `pane` leaves the cycle: 15-module cycle with 6 mutual pairs inside + `login`/`signin` 1 pair = 7);
/// 16 and 12 since M28-P10-S12 (`parts::Memory` calls `vdisplay::info`, sets `virtual_display`, and passes `vd_figure` into `memory::annotate`, so `memory` names `vdisplay` no more and the `memory`/`vdisplay` pair dissolves);
/// 16 and 13 since M28-P10-S11 (`client` leaf holds `cli`'s socket helpers and `real_screen_cli` takes `computer::real::cli`, so `cli` leaves the cycle and `memory`/`vdisplay` split off into their own 2-module SCC; S10 moved `capture_files` out of `screentools` without changing `19 / 15`);
/// 19 and 15 since M28-P10-S9 (`Session::waits_for_person` and `pending_state::starts_later` moved into `lico-core 0.0.3`, removing `pending::waits` and `screentools::is_tool`, so `transfer -> pending` and `pending -> screentools` are cut);
/// 19 and 17 since M28-P10-S8 (`new_session` dispatches local vs SSH before `folders::prepare` / `ssh_remote::prepare_remote`, so `ssh_remote` names `folders` no more, and `ssh_remote` and `chats` leave the cycle; `fsview` already left in S2; `folders -> chats` cut cleanly in S7);
/// 21 and 17 since M28-P10-S6 (the default home of Codex is `native`'s and the Native entries with the count of their chats are the module `native_entries` above both, so
/// `native` names the chats no more and is in the cycle no more);
/// 22 and 18 since M28-P10-S5 (the codec of a registry record is the leaf `settings_record`, so the registry names the folders no more and is in the cycle no more);
/// 23 and 19 since M28-P10-S4 (the host's settings file is the leaf `host_settings` and `apply_settings`, which named the folders and the panes, is `admin`'s, so the clipboard and `mcp`
/// are in the cycle no more);
/// 25 and 20 since M28-P10-S3 (the safe open of a file and the PNG header are the leaves `safe_open` and `png_head`, so `capture`, `pasted` and `computer` name the clipboard no more);
/// 27 and 21 since S2 (the check of a folder is the leaf `folder_check`, so `worktree`, `chats` and `fsview` name `folders` no more for it); 29 and 23 since S1 (`valid_session_id` left the
/// registry for the kernel's `wire`, so `handoff` and `inbox_read` name the registry no more); 31 and 23 before (M28-P07e).
const BIGGEST_CYCLE: usize = 0;
const TWO_WAY_PAIRS: usize = 0;

#[test]
fn the_adapter_of_the_local_kind_and_the_port_stay_outside_the_cycle_of_the_hubs() {
    let g = host_graph();
    let biggest = g.sccs.iter().map(Vec::len).max().unwrap_or(0);
    assert_eq!(biggest, BIGGEST_CYCLE, "(the pinned size, see BIGGEST_CYCLE; 31 since M28-P07e: `core`, `session`, `hooks`, `program` and the plain-data leaves left it, and `input` and `readback` took what the core asked of the modules above it; 45 since M28-P07d: `ipc`, `admin`, `lifecycle`, `continuation`, `records` and `search` left it when the lower modules stopped naming the top of the host; 51 since M28-P07b: `hooks` joined it) the cycle of the hubs is the one measured in M15-P01 (48), the two modules that joined it in M24, pane (P05) and mcp (P05b), and the six that joined it in M25: signin (P13), offered_probe (P14e), agy_store (P26), held (P30), continuation (P19, the record of a session as the file another program reads) and records (P20, the readers of the programs' own past records, named by the host operation that continues a conversation); a new kind of session must not make it larger; it went from 56 to 54 in M28-P01, when the small shared leaves became the component lico-util and the edges through them left the library, from 54 to 53 in M28-P05b, when the text of what the programs say (leads, lines, marks and the cleaning that lived in codex) became the component lico-text, and from 53 to 52 in M28-P05c, when the reader of the store that agy keeps (agy_store, one of the six that had joined in M25) became the component lico-agy-store, and the number goes down when the module split takes modules out of it; and 50 since M28-P07a, when claude and codex left it behind the port program");
    assert_eq!(g.mutual_pairs, TWO_WAY_PAIRS, "the two-way pairs in the cycles (see TWO_WAY_PAIRS)");
    let in_cycle = |m: &str| g.sccs.iter().any(|c| c.len() > 1 && c.iter().any(|x| x == m));
    assert!(!in_cycle("local"), "the adapter is not part of the cycle");
    let importers = |m: &str| g.prod.keys().filter(|(_, to)| to == m).map(|(from, _)| from.as_str()).collect::<Vec<_>>();
    assert!(importers("local").is_empty(), "no module of the library names the adapter");
    let main = fs::read_to_string(Path::new(env!("CARGO_MANIFEST_DIR")).join("../../src/host/lico/src/main.rs")).unwrap();
    assert!(main.contains("local::register()"), "the executable is what names it (the root of the program moved out of the library with the cut of M26-P03; through `local::register()` since M28-P06c, like the browser)");
    assert!(g.prod.keys().all(|(from, to)| from != "driver" && to != "driver"), "the port is the component `lico-driver` since M28-P06c: no module of the library is called driver, and what the port may depend on (`serde_json` alone) is fenced by its manifest and by `cargo xtask check`");
    for hub in ["core", "session", "folders", "transfer", "handoff", "codex"] {
        assert!(g.prod.keys().all(|(from, to)| !(to == "local" && from == hub)), "{hub} must not name the adapter");
    }
}

#[test]
fn the_browser_adapter_stays_outside_the_cycle_of_the_hubs_and_only_the_root_names_it() {
    let g = host_graph();
    assert_eq!(g.sccs.iter().map(Vec::len).max().unwrap_or(0), BIGGEST_CYCLE, "(the pinned size, see BIGGEST_CYCLE; 31 since M28-P07e: `core`, `session`, `hooks`, `program` and the plain-data leaves left it, and `input` and `readback` took what the core asked of the modules above it; 45 since M28-P07d: `ipc`, `admin`, `lifecycle`, `continuation`, `records` and `search` left it when the lower modules stopped naming the top of the host; 51 since M28-P07b: `hooks`, the registry of the parts, is named by the core and names it; six modules left the core's names) M17-P06 must not make the cycle of the hubs larger (48 before and after; 50 since the pane tool of M24: pane and mcp; 56 since M25: signin, offered_probe, agy_store, held, continuation and records; 54 since M28-P01, when two modules left it with the shared leaves; 53 since M28-P05b, when one more left it with the text of what the programs say; 52 since M28-P05c, when agy_store left it as the component lico-agy-store); and 50 since M28-P07a, when claude and codex left it behind the port program");
    let in_cycle = |m: &str| g.sccs.iter().any(|c| c.len() > 1 && c.iter().any(|x| x == m));
    assert!(!in_cycle("browser"), "the adapter is not part of the cycle");
    let importers = |m: &str| g.prod.keys().filter(|(_, to)| to == m).map(|(from, _)| from.as_str()).collect::<Vec<_>>();
    assert!(importers("browser").is_empty(), "no module of the library names the adapter");
    let main = fs::read_to_string(Path::new(env!("CARGO_MANIFEST_DIR")).join("../../src/host/lico/src/main.rs")).unwrap();
    assert!(main.contains("browser::register()"), "the executable is what names it (M26-P03)");
    for hub in ["core", "ipc", "http", "cli", "session", "folders", "transfer", "handoff", "codex", "admin"] {
        assert!(g.prod.keys().all(|(from, to)| !(to == "browser" && from == hub)), "{hub} must not name the adapter");
    }
    let hostd = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../src/host/hostd/src");
    for moved in ["ops.rs", "engine.rs", "installer.rs", "supervisor.rs", "profile.rs", "map.rs", "watch.rs", "window_ops.rs"] {
        assert!(!hostd.join("browser").join(moved).exists(), "{moved} is the component `lico-browser` since M28-P06i: the adapter is not the host's, only its glue is");
    }
}

/// `M28-P08`: seven tests of the host wrote the 25 fields of `Config` and the 11 of `Shared` by hand. Only the start of the host and the builder of the tests (`test_shared.rs`) say what a `Shared`
/// is made of; any other file of the host that does is a new copy to be turned into `test_shared::shared_with`.
#[test]
fn only_the_start_of_the_host_and_the_test_builder_write_a_shared_state_by_hand() {
    fn rust_files(dir: &Path, out: &mut Vec<std::path::PathBuf>) {
        for e in fs::read_dir(dir).unwrap() {
            let path = e.unwrap().path();
            if path.is_dir() {
                rust_files(&path, out);
            } else if path.extension().is_some_and(|x| x == "rs") {
                out.push(path);
            }
        }
    }
    let hostd = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../src/host/hostd/src");
    let hostd_tests = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tests/host/hostd/unit");
    let mut files = Vec::new();
    rust_files(&hostd, &mut files);
    rust_files(&hostd_tests, &mut files);
    assert!(files.len() > 20, "the host's source is walked");
    let writers: Vec<String> = files
        .iter()
        .filter(|f| fs::read_to_string(f).unwrap().contains("pending_creates:"))
        .map(|f| {
            f.strip_prefix(&hostd)
                .or_else(|_| f.strip_prefix(&hostd_tests))
                .unwrap()
                .to_string_lossy()
                .into_owned()
        })
        .collect();
    let mut writers = writers;
    writers.sort();
    assert_eq!(writers, ["host.rs", "test_shared.rs"], "a `Shared` is written by hand only at the start of the host and in the test builder");
}

#[test]
fn the_agy_glue_stays_outside_the_cycle_of_the_hubs_and_only_the_start_of_the_host_names_it() {
    let hostd = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../src/host/hostd/src");
    let g = host_graph();
    assert_eq!(g.sccs.iter().map(Vec::len).max().unwrap_or(0), BIGGEST_CYCLE, "(the pinned size, see BIGGEST_CYCLE; 31 since M28-P07e: `core`, `session`, `hooks`, `program` and the plain-data leaves left it, and `input` and `readback` took what the core asked of the modules above it; 45 since M28-P07d: `ipc`, `admin`, `lifecycle`, `continuation`, `records` and `search` left it when the lower modules stopped naming the top of the host; 51 since M28-P07b: `hooks`, the registry of the parts, is named by the core and names it; six modules left the core's names) the glue of agy (the surface the component `lico-agy` asks of one session) must not make the cycle of the hubs larger; it is 52 since M28-P05c and the protocol, the mapping and the process of agy left the library with M28-P06g, which took four modules out of the whole graph and none out of the cycle; and 50 since M28-P07a, when claude and codex left it behind the port program");
    let in_cycle = |m: &str| g.sccs.iter().any(|c| c.len() > 1 && c.iter().any(|x| x == m));
    assert!(!in_cycle("agy"), "the glue is not part of the cycle");
    let importers = |m: &str| g.prod.keys().filter(|(_, to)| to == m).map(|(from, _)| from.as_str()).collect::<Vec<_>>();
    assert_eq!(importers("agy"), ["host"], "only the start of the host names the glue");
    let host = fs::read_to_string(hostd.join("host.rs")).unwrap();
    assert!(host.contains("agy::Port::new("), "the start of the host plugs the glue into the driver port");
    for moved in ["conn.rs", "map.rs"] {
        assert!(!hostd.join("agy").join(moved).exists(), "{moved} is the component `lico-agy` since M28-P06g: the protocol and the mapping are not the host's");
    }
}

#[test]
fn the_two_provider_programs_are_outside_the_cycle_of_the_hubs_and_no_module_names_them() {
    let hostd = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../src/host/hostd/src");
    let g = host_graph();
    assert_eq!(g.sccs.iter().map(Vec::len).max().unwrap_or(0), BIGGEST_CYCLE, "(the pinned size, see BIGGEST_CYCLE; 31 since M28-P07e: `core`, `session`, `hooks`, `program` and the plain-data leaves left it, and `input` and `readback` took what the core asked of the modules above it; 45 since M28-P07d: `ipc`, `admin`, `lifecycle`, `continuation`, `records` and `search` left it when the lower modules stopped naming the top of the host; 51 since M28-P07b: `hooks`, the registry of the parts, is named by the core and names it; six modules left the core's names) claude and codex asked the session and the core by name and were asked for by name by nine modules; behind the port `program` (M28-P07a) they are two modules fewer in the cycle");
    let in_cycle = |m: &str| g.sccs.iter().any(|c| c.len() > 1 && c.iter().any(|x| x == m));
    for adapter in ["claude", "codex"] {
        assert!(!in_cycle(adapter), "{adapter} is behind the port: nothing of the hubs is below it by name");
        let importers: Vec<&str> = g.prod.keys().filter(|(_, to)| to == adapter).map(|(from, _)| from.as_str()).collect();
        assert_eq!(importers, ["lib"], "{adapter} is named in production only by the start of the host (lib.rs, `register_programs`), by no module");
    }
    assert!(!g.prod.keys().any(|(from, to)| from == "program" || to == "program"), "the port is a module of the component `lico-core` since M28-P07f, not of the host: the host names it through the re-export only");
    let lib = fs::read_to_string(hostd.join("lib.rs")).unwrap();
    assert!(lib.contains("claude::register();") && lib.contains("codex::register();"), "the start of the host registers both programs");
}

#[test]
fn the_core_names_none_of_the_parts_that_take_a_share_in_the_life_of_a_session() {
    let hostd = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../src/host/hostd/src");
    let g = host_graph();
    let in_cycle = |m: &str| g.sccs.iter().any(|c| c.len() > 1 && c.iter().any(|x| x == m));
    assert!(!g.prod.keys().any(|(from, to)| from == "hooks" || to == "hooks"), "the registry is a module of the component `lico-core` since M28-P07f: no module of the host is called hooks");
    assert!(!in_cycle("parts"), "the parts name the modules and nobody names them but the start of the host");
    let importers: Vec<&str> = g.prod.keys().filter(|(_, to)| to == "parts").map(|(from, _)| from.as_str()).collect();
    assert_eq!(importers, ["lib"], "only the start of the host (`register_parts`) names the parts");
    for part in ["held", "native", "signin", "tools", "worktree", "folders", "parts", "claude", "codex"] {
        assert!(!kernel_text().contains(&format!("crate::{part}::")), "the kernel asks `hooks` and `program`, it does not name {part}");
    }
    let lib = fs::read_to_string(hostd.join("lib.rs")).unwrap();
    assert!(lib.contains("parts::register();"), "the start of the host registers the parts");
}

#[test]
fn the_shared_state_has_no_field_of_a_type_that_another_module_owns() {
    let hostd = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../src/host/hostd/src");
    let core = fs::read_to_string(Path::new(env!("CARGO_MANIFEST_DIR")).join("../../components/core/src/core.rs")).unwrap();
    let start = core.find("pub struct Shared {").expect("the shared state is declared in the core");
    let body = &core[start..start + core[start..].find("\n}").expect("the struct ends")];
    for owner in ["accounts", "login", "clipwrite", "call_room", "pane", "calls", "chats", "pending", "transfer", "registry"] {
        assert!(!body.contains(&format!("{owner}::")), "the shared state names a type of `{owner}`: it keeps a `slot::Slot` and the module takes it out with its own `of(shared)`");
    }
    for module in ["accounts", "login", "clipwrite", "call_room", "pane"] {
        let path = if module == "clipwrite" {
            Path::new(env!("CARGO_MANIFEST_DIR")).join("../../components/screen-tools/src/clipwrite/mod.rs")
        } else if module == "call_room" {
            Path::new(env!("CARGO_MANIFEST_DIR")).join("../../components/calls/src/call_room/mod.rs")
        } else {
            hostd.join(format!("{module}.rs"))
        };
        let text = fs::read_to_string(path).unwrap();
        assert!(text.contains("pub fn of("), "{module} takes its state out of the slot with `of(shared)`");
    }
}

#[test]
fn the_top_of_the_host_is_named_by_nothing_below_it() {
    let g = host_graph();
    let in_cycle = |m: &str| g.sccs.iter().any(|c| c.len() > 1 && c.iter().any(|x| x == m));
    for top in ["ipc", "http_api", "admin", "lifecycle"] {
        assert!(!in_cycle(top), "{top} is above the cycle of the hubs: the lower modules reach it through `hooks` or `wire`, never by name");
    }
    let mut importers: Vec<&str> = g.prod.keys().filter(|(_, to)| to == "ipc").map(|(from, _)| from.as_str()).collect();
    importers.sort_unstable();
    assert_eq!(importers, ["host", "http_api", "parts"], "only the start of the host, the listener of the control API and the part that gives the kernel the tools and the listeners name `ipc`");
    let importers: Vec<&str> = g.prod.keys().filter(|(_, to)| to == "http_api").map(|(from, _)| from.as_str()).collect();
    assert_eq!(importers, ["host"], "only the start of the host names the listener of the control API; the tools server shares `http`, which names no module of the top");
    let wire_names: Vec<&str> = g.prod.keys().filter(|(from, _)| from == "wire").map(|(_, to)| to.as_str()).collect();
    assert!(wire_names.is_empty(), "`wire` is a leaf: {wire_names:?}");
}

/// The text of every source file of the component `lico-core`, with the line and file names of nothing: what the kernel names is looked for in it.
fn kernel_text() -> &'static str {
    KERNEL_TEXT.get_or_init(|| {
        fn walk(dir: &Path, out: &mut String) {
            for entry in fs::read_dir(dir).unwrap() {
                let path = entry.unwrap().path();
                if path.is_dir() {
                    walk(&path, out);
                } else if path.extension().is_some_and(|e| e == "rs") {
                    out.push_str(&fs::read_to_string(&path).unwrap());
                    out.push('\n');
                }
            }
        }
        let mut out = String::new();
        walk(&Path::new(env!("CARGO_MANIFEST_DIR")).join("../../components/core/src"), &mut out);
        out
    })
}

#[test]
fn the_kernel_of_the_host_is_the_component_lico_core_names_no_module_of_the_host_and_only_the_host_names_it() {
    let component = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../components/core");
    let lib = fs::read_to_string(component.join("src/lib.rs")).unwrap();
    let modules: Vec<&str> = lib.lines().filter_map(|l| l.strip_prefix("pub mod ")).map(|l| l.trim_end_matches(';')).collect();
    for expected in ["core", "session", "hooks", "program", "slot", "wire", "flags", "kept", "peer_turn", "pending_state", "grants", "echo", "stamps", "approvals"] {
        assert!(modules.contains(&expected), "{expected} is a module of the kernel");
    }
    let text = kernel_text();
    let mut rest = text;
    while let Some(at) = rest.find("crate::") {
        let name: String = rest[at + 7..].chars().take_while(|c| c.is_alphanumeric() || *c == '_').collect();
        assert!(modules.contains(&name.as_str()), "the kernel names `crate::{name}`, which is not one of its own modules: reach a module of the host through `hooks` (the trait `Part`) or `program`, or move the code above the kernel");
        rest = &rest[at + 7..];
    }
    let manifest = fs::read_to_string(component.join("Cargo.toml")).unwrap();
    assert!(!manifest.contains("lico-host") && !manifest.contains("lico-gui"), "the kernel depends on no part of the program");
    for dir in ["../../components", "../../src/host"] {
        for entry in fs::read_dir(Path::new(env!("CARGO_MANIFEST_DIR")).join(dir)).unwrap() {
            let path = entry.unwrap().path().join("Cargo.toml");
            let Ok(toml) = fs::read_to_string(&path) else { continue };
            let names_it = toml.contains("lico-core = {") && !toml.starts_with("[package]\nname = \"lico-core\"");
            let owner = path.parent().unwrap().file_name().unwrap().to_str().unwrap().to_string();
            assert_eq!(
                names_it,
                matches!(
                    owner.as_str(),
                    "hostd"
                        | "host-fs"
                        | "host-guard"
                        | "ssh"
                        | "gui-editor"
                        | "gui-files"
                        | "gui-transcript"
                        | "chats"
                        | "screen-tools"
                        | "cli"
                        | "calls"
                ),
                "only the host and its extracted host-domain components depend on `lico-core` (found in {owner})"
            );
        }
    }
    let leaves = ["flags", "kept", "peer_turn", "grants", "wire", "echo", "slot"];
    for leaf in leaves {
        let file = component.join("src").join(format!("{leaf}.rs"));
        assert!(!fs::read_to_string(&file).unwrap().contains("crate::"), "{leaf} is a leaf of the kernel and names no module");
    }
    let lines = |file: &str| fs::read_to_string(component.join("src").join(file)).unwrap().lines().count();
    assert!(lines("core.rs") <= 800 && lines("session.rs") <= 800, "the files of the kernel are under the limit of 800 lines, with no entry in the size allowlist");
    let host_lib = fs::read_to_string(Path::new(env!("CARGO_MANIFEST_DIR")).join("../../src/host/hostd/src/lib.rs")).unwrap();
    assert!(host_lib.contains("pub use lico_core::{approvals, core,"), "the host takes the modules of the kernel by name");
}
