use super::*;

#[test]
fn private_is_anonymous_plus_shared_memory_and_a_file_mapping_counts_for_rss_only() {
    let text = "Name:\tx\nVmRSS:\t  109000 kB\nRssAnon:\t   3000 kB\nRssFile:\t 106000 kB\nRssShmem:\t   500 kB\nThreads:\t4\n";
    assert_eq!(split(text), (3500, 109000));
    assert_eq!(split("Name:\tx\n"), (0, 0), "a kernel without the fields gives nothing, not a guess");
}

#[test]
fn a_look_sums_the_agent_and_its_descendants_by_the_children_files_and_by_a_scan_and_leaves_a_gone_agent_blank() {
    let mut child = std::process::Command::new("sh").args(["-c", "sleep 5 & wait"]).spawn().unwrap();
    let root = child.id();
    for files in [true, false] {
        if files && !has_children_files() {
            continue;
        }
        let mut found = Figure::default();
        for _ in 0..40 {
            found = walk_with(&[root], files).get(&root).copied().unwrap_or_default();
            if found.processes >= 2 {
                break;
            }
            std::thread::sleep(Duration::from_millis(50));
        }
        assert_eq!(found.processes, 2, "the shell and its background sleep (children files: {files}): {found:?}");
        assert!(found.rss_kb > 0 && found.private_kb <= found.rss_kb, "a shell and a sleep hold next to nothing of their own, only their libraries: {found:?}");
        assert!(walk_with(&[0x7fff_fff0], files).is_empty(), "a process that is not there is left out, not an error (children files: {files})");
    }
    let _ = (child.kill(), child.wait());
}

#[test]
fn a_listing_longer_than_a_page_is_looked_at_by_a_scan_and_a_short_one_is_not() {
    if !has_children_files() {
        return;
    }
    assert!(ONE_PAGE < 4096, "the kernel hands a children file out in pages of 4096 bytes");
    PAGE.with(|p| p.set(40)); // 16 children list at least 48 bytes (a pid has two digits or more, and a space); one child lists 8 at most
    let me = std::process::id();
    let scans = || SCANS.with(Cell::get);
    let before = scans();
    walk_with(&[me], true);
    assert_eq!(scans(), before, "no child of this thread, or one: read from the files");
    let mut kids: Vec<_> = (0..16).map(|_| std::process::Command::new("sleep").arg("5").spawn().unwrap()).collect();
    let found = walk_with(&[me], true).get(&me).copied().unwrap_or_default();
    assert!(found.processes >= 17 && scans() == before + 1, "the test and its 16 sleeps (scans: {}): {found:?}", scans() - before);
    for k in &mut kids {
        let _ = (k.kill(), k.wait());
    }
}

#[test]
fn trim_heap_returns_dropped_large_buffer_pages_to_the_kernel() {
    if std::env::var_os("LICO_TEST_TRIM_SUBPROC").is_none() {
        let out = std::process::Command::new(std::env::current_exe().unwrap())
            .env("LICO_TEST_TRIM_SUBPROC", "1")
            .args([
                "--exact",
                "memory::tests::trim_heap_returns_dropped_large_buffer_pages_to_the_kernel",
                "--nocapture",
            ])
            .output()
            .unwrap();
        assert!(
            out.status.success(),
            "isolated trim_heap probe failed: {}\n{}",
            String::from_utf8_lossy(&out.stdout),
            String::from_utf8_lossy(&out.stderr)
        );
        return;
    }
    init_allocator();
    let baseline = own().private_kb;
    let buf = std::thread::spawn(|| {
        let mut out = Vec::new();
        let chunk = vec![0x5au8; 256 * 1024];
        for _ in 0..12 {
            out.extend_from_slice(&chunk);
        }
        out.shrink_to_fit();
        out
    })
    .join()
    .unwrap();
    std::hint::black_box(&buf);
    let peak = own().private_kb;
    assert!(peak >= baseline + 2400, "baseline={baseline} kB, peak={peak} kB");
    drop(buf);
    lico_util::heap::trim_heap();
    let after = own().private_kb;
    assert!(peak.saturating_sub(after) >= 2000, "expected >= 2000 kB reclaimed across worker thread: baseline={baseline} kB, peak={peak} kB, after={after} kB");
}

#[cfg(all(target_os = "linux", target_env = "gnu"))]
#[test]
fn arena_cap_limits_glibc_arenas_across_16_threads() {
    if std::env::var_os("LICO_TEST_ARENA_CAP_SUBPROC").is_none() {
        let out = std::process::Command::new(std::env::current_exe().unwrap())
            .env("LICO_TEST_ARENA_CAP_SUBPROC", "1")
            .args([
                "--exact",
                "memory::tests::arena_cap_limits_glibc_arenas_across_16_threads",
                "--nocapture",
            ])
            .output()
            .unwrap();
        assert!(
            out.status.success(),
            "isolated arena_cap probe failed: {}\n{}",
            String::from_utf8_lossy(&out.stdout),
            String::from_utf8_lossy(&out.stderr)
        );
        return;
    }
    init_allocator();
    let start_barrier = std::sync::Arc::new(std::sync::Barrier::new(16));
    let hold_barrier = std::sync::Arc::new(std::sync::Barrier::new(16));
    let handles: Vec<_> = (0..16)
        .map(|_| {
            let b1 = start_barrier.clone();
            let b2 = hold_barrier.clone();
            std::thread::spawn(move || {
                b1.wait();
                let mut chunks: Vec<Vec<u8>> = (0..64).map(|_| vec![0x3cu8; 4096]).collect();
                for c in &mut chunks {
                    c[0] = 0x5a;
                    c[4095] = 0xa5;
                }
                std::hint::black_box(&chunks);
                b2.wait();
                drop(chunks);
            })
        })
        .collect();
    for h in handles {
        h.join().unwrap();
    }
    lico_util::heap::trim_heap();
    let smaps = fs::read_to_string("/proc/self/smaps").unwrap();
    let mut arenas = 0usize;
    let mut cur_aligned_anon = false;
    for line in smaps.lines() {
        if let Some((range, rest)) = line.split_once(' ') {
            if let Some((start_hex, _end_hex)) = range.split_once('-') {
                // Anonymous rw-p mappings aligned to 64 MiB are glibc secondary heap arenas.
                cur_aligned_anon = start_hex.len() >= 7
                    && start_hex.ends_with("000000")
                    && start_hex.chars().rev().nth(6).is_some_and(|c| matches!(c, '0' | '4' | '8' | 'c'))
                    && rest.starts_with("rw-p ")
                    && !rest.contains(" /")
                    && !rest.contains("[heap]")
                    && !rest.contains("[stack");
            }
        } else if cur_aligned_anon {
            if let Some(kb) = line.strip_prefix("Anonymous:").and_then(|s| s.split_whitespace().next()).and_then(|s| s.parse::<u64>().ok()) {
                if kb > 0 {
                    arenas += 1;
                }
                cur_aligned_anon = false;
            }
        }
    }
    assert!(arenas <= 4, "expected <= 4 64-MiB-aligned glibc arenas with M_ARENA_MAX=2 across 16 contending threads, got {arenas}");
}

#[test]
fn the_figure_also_names_the_largest_single_process_of_the_tree() {
    let mut child = std::process::Command::new("sleep").arg("5").spawn().unwrap();
    let me = std::process::id();
    let found = walk(&[me]);
    let f = found.get(&me).copied().expect("this process is walked");
    let _ = child.kill();
    let _ = child.wait();
    assert!(f.processes >= 2, "this process and its child: {f:?}");
    assert!(f.max_rss_kb > 0 && f.max_rss_kb < f.rss_kb, "the largest is one of the processes, the sum is more: {f:?}");
    assert_eq!(f.main_rss_kb, f.max_rss_kb, "and it is the program itself");
    assert!(f.max_rss_kb >= own().rss_kb / 2, "this test process is the larger one: {f:?}");
}

#[test]
fn annotate_merges_virtual_display_figure_and_respects_state_and_cache() {
    struct PidGuard(u32);
    impl Drop for PidGuard {
        fn drop(&mut self) {
            let mut c = cache();
            c.asked.remove(&self.0);
            c.figures.remove(&self.0);
        }
    }
    let pid1 = 0x7fff_ff01;
    let pid2 = 0x7fff_ff02;
    let _g1 = PidGuard(pid1);
    let _g2 = PidGuard(pid2);
    let w = crate::test_shared::world(&[crate::test_shared::ONE]);
    let found = crate::core::find(&w.shared, crate::test_shared::ONE).unwrap();

    {
        let mut c = cache();
        c.figures.insert(pid1, Figure { private_kb: 100, rss_kb: 200, max_rss_kb: 150, main_rss_kb: 120, processes: 2 });
    }

    let mut s = found.lock().unwrap();
    s.state = State::Running;
    s.agent_pid = pid1;

    let mut entry = json!({});
    annotate(&mut entry, &s, None);
    assert_eq!(entry["memory"], json!({"private_kb": 100, "rss_kb": 200, "max_rss_kb": 150, "main_rss_kb": 120, "processes": 2}));
    assert!(cache().asked.contains(&pid1));

    let mut entry_hi = json!({});
    annotate(&mut entry_hi, &s, Some(Figure { private_kb: 40, rss_kb: 80, max_rss_kb: 300, main_rss_kb: 300, processes: 1 }));
    assert_eq!(entry_hi["memory"], json!({"private_kb": 140, "rss_kb": 280, "max_rss_kb": 300, "main_rss_kb": 120, "processes": 3}));

    let mut entry_lo = json!({});
    annotate(&mut entry_lo, &s, Some(Figure { private_kb: 10, rss_kb: 20, max_rss_kb: 50, main_rss_kb: 50, processes: 1 }));
    assert_eq!(entry_lo["memory"], json!({"private_kb": 110, "rss_kb": 220, "max_rss_kb": 150, "main_rss_kb": 120, "processes": 3}));

    s.agent_pid = pid2;
    let mut entry_uncached = json!({});
    annotate(&mut entry_uncached, &s, Some(Figure { private_kb: 10, rss_kb: 20, max_rss_kb: 50, main_rss_kb: 50, processes: 1 }));
    assert!(entry_uncached.get("memory").is_none());
    assert!(cache().asked.contains(&pid2));

    s.agent_pid = 0;
    let mut entry_nopid = json!({});
    annotate(&mut entry_nopid, &s, None);
    assert!(entry_nopid.get("memory").is_none());

    s.agent_pid = pid1;
    s.state = State::Exited;
    let mut entry_exited = json!({});
    annotate(&mut entry_exited, &s, None);
    assert!(entry_exited.get("memory").is_none());
}
