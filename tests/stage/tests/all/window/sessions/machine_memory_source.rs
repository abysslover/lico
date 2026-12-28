//! M28-P09-S6c: a host started by a test is told the memory of its machine by a file of the test, not by the machine the tests run on (`LICO_MEMINFO`).

use lico_stage::{host, Desk, Folder, Start};
use serde_json::{json, Value};

const MACHINE_TOTAL_KB: u64 = 16 << 20;
const MACHINE_AVAILABLE_KB: u64 = 8 << 20;

fn usual() -> Value {
    json!({"available_kb": MACHINE_AVAILABLE_KB, "total_kb": MACHINE_TOTAL_KB})
}

/// What the machine the tests run on says now (never equal to the rig's file: no machine has exactly 16 GiB in total).
fn real_machine() -> (u64, u64) {
    let text = std::fs::read_to_string("/proc/meminfo").expect("/proc/meminfo");
    let get = |key: &str| {
        text.lines()
            .find_map(|l| l.strip_prefix(key)?.split_whitespace().next()?.parse::<u64>().ok())
            .unwrap_or_else(|| panic!("missing {key} in /proc/meminfo"))
    };
    (get("MemAvailable:"), get("MemTotal:"))
}

#[test]
fn a_host_started_by_the_rig_says_the_memory_of_the_rigs_file_and_a_test_may_name_another() {
    let (_, real_total) = real_machine();
    assert_ne!(real_total, MACHINE_TOTAL_KB, "the figures of the rig could be taken for those of this machine");

    {
        let folder = Folder::new();
        let h = host(&folder, Start { sessions: 1, producing: 0, ..Start::default() });
        assert_eq!(h.conn().call(json!({"op": "status"}))["machine_memory"], usual());
    }

    {
        let folder = Folder::new();
        let low = folder.join("low");
        std::fs::write(&low, "MemTotal:        1000000 kB\nMemAvailable:     140000 kB\n").unwrap();
        let h = host(&folder, Start { sessions: 1, producing: 0, ..Start::default() }.env("LICO_MEMINFO", low));
        assert_eq!(h.conn().call(json!({"op": "status"}))["machine_memory"], json!({"available_kb": 140_000, "total_kb": 1_000_000}));
    }
}

#[test]
fn the_window_of_a_test_says_nothing_of_low_memory_unless_the_test_gives_it_a_machine_that_is_low() {
    {
        let desk = Desk::new();
        let w = desk.open();
        assert_eq!(
            w.conn().call(json!({"op": "status"}))["machine_memory"],
            usual(),
            "the host the window started for itself is told by the same file",
        );
        let line = w.when(|u| u["memory"]["total"].as_str().filter(|t| t.contains("host ")).map(str::to_string));
        assert!(!line.contains("free"), "{line}");
    }

    {
        let desk = Desk::new();
        let low = desk.folder.join("low");
        std::fs::write(&low, "MemTotal:        1000000 kB\nMemAvailable:     140000 kB\n").unwrap();
        desk.set("LICO_MEMINFO", low);
        let w = desk.open();
        assert_eq!(w.conn().call(json!({"op": "status"}))["machine_memory"], json!({"available_kb": 140_000, "total_kb": 1_000_000}));
        let line = w.when(|u| u["memory"]["total"].as_str().filter(|t| t.contains("free")).map(str::to_string));
        assert!(line.starts_with("free 14% "), "{line}");
    }
}
