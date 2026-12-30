use super::*;

fn params<'a>(font: Option<&'a Path>, ca: Option<&'a Path>) -> Params<'a> {
    Params { engine_dir: Path::new("/work/u/.local/share/lico/browser/moli-v1.1.25"), font_dir: font, scratch: Path::new("/state/browser/scratch-1"), cdp_port: 41000, guard_port: 42000, proxy_url: "http://lico:GUARDTOKEN@127.0.0.1:42000", ca_bundle: ca, gpu: false, card: false }
}

fn system() -> Vec<PathBuf> {
    SYSTEM_DIRS.iter().map(PathBuf::from).collect()
}

#[test]
fn the_profile_is_exactly_the_one_decided_and_nothing_else() {
    let font = PathBuf::from("/usr/share/fonts/truetype/nanum");
    let ca = PathBuf::from("/etc/ssl/certs/ca-certificates.crt");
    let c = confinement(&params(Some(&font), Some(&ca)), &system());
    assert_eq!(c.read_exec, ["/work/u/.local/share/lico/browser/moli-v1.1.25", "/usr", "/lib", "/lib64"].map(PathBuf::from).to_vec());
    assert_eq!(c.read, ["/etc/ld.so.cache", "/dev/urandom", "/etc/ssl/certs/ca-certificates.crt", "/usr/share/fonts/truetype/nanum"].map(PathBuf::from).to_vec());
    assert_eq!(c.read_write, ["/state/browser/scratch-1", "/dev/null"].map(PathBuf::from).to_vec());
    assert_eq!((c.connect_ports.clone(), c.bind_ports.clone()), (vec![42000], vec![41000]), "TCP to the guard only; bind the CDP port only");
    assert!(!c.connect_ports.iter().chain(&c.bind_ports).any(|p| matches!(p, 80 | 443 | 53)), "no 80, 443 or DNS");
    assert_eq!(c.cwd, PathBuf::from("/state/browser/scratch-1"));
    let names: Vec<&str> = c.env.iter().map(|(k, _)| k.as_str()).collect();
    assert_eq!(names, ["HOME", "TMPDIR", "FONTCONFIG_FILE", "HTTP_PROXY", "HTTPS_PROXY", "http_proxy", "https_proxy", "ALL_PROXY"], "the whole environment");
    assert!(!c.env.iter().any(|(k, _)| k == "PATH" || k == "DISPLAY" || k.contains("PRIVATE") || k.contains("TOKEN") || k == "NO_PROXY"), "nothing from the host, no token, no way around the proxy");
    let get = |k: &str| c.env.iter().find(|(n, _)| n == k).map(|(_, v)| v.as_str()).unwrap();
    assert_eq!((get("HOME"), get("TMPDIR")), ("/state/browser/scratch-1", "/state/browser/scratch-1"), "HOME and the temporary directory are the empty scratch directory");
    assert_eq!(get("FONTCONFIG_FILE"), "/state/browser/scratch-1/fonts.conf");
    for k in ["HTTP_PROXY", "HTTPS_PROXY", "http_proxy", "https_proxy", "ALL_PROXY"] {
        assert_eq!(get(k), "http://lico:GUARDTOKEN@127.0.0.1:42000", "{k}");
    }
    assert_eq!(c.limits, Limits { address_space: None, data: Some(4 << 30), cpu_seconds: None, open_files: Some(1024) });
}

#[test]
fn an_engine_that_draws_3d_gets_the_card_and_nothing_else_more() {
    let plain = confinement(&params(None, None), &system());
    let with = Params { gpu: true, card: true, ..params(None, None) };
    let c = confinement(&with, &system());
    assert_eq!(c.read[plain.read.len()..], [PathBuf::from("/etc/vulkan/icd.d")]);
    assert_eq!(c.read_write[plain.read_write.len()..], ["/dev/nvidiactl", "/dev/nvidia0"].map(PathBuf::from));
    assert_eq!((c.read_exec, c.connect_ports, c.bind_ports, c.env, c.limits), (plain.read_exec, plain.connect_ports, plain.bind_ports, plain.env, plain.limits), "the rest of the fence is the same");
    assert_eq!(args(&with), ["serve", "--host", "127.0.0.1", "--port", "41000", "--layout", "--resource", "--realtime", "--screencast-interval-ms", "16", "--log-level", "warn"]);
}

#[test]
fn without_a_card_the_fence_of_that_engine_is_the_one_of_every_engine() {
    let c = confinement(&Params { gpu: true, ..params(None, None) }, &system());
    let plain = confinement(&Params { card: true, ..params(None, None) }, &system());
    assert_eq!((c.read, c.read_write), (plain.read, plain.read_write), "a card opens nothing to an engine that draws no 3D");
    assert!(card_is_here(&|_: &Path| true) && !card_is_here(&|p: &Path| p != Path::new("/dev/nvidia0")) && !card_is_here(&|p: &Path| p.starts_with("/dev")));
}

#[test]
fn without_a_font_directory_or_a_bundle_nothing_more_is_readable() {
    let c = confinement(&params(None, None), &system());
    assert_eq!(c.read, ["/etc/ld.so.cache", "/dev/urandom"].map(PathBuf::from).to_vec());
    let bare = args(&params(None, None));
    assert!(!bare.iter().any(|a| a == "--ca-cert"), "{bare:?}");
}

#[test]
fn the_arguments_are_the_serve_line_the_trial_proved_and_carry_no_secret() {
    let ca = PathBuf::from("/etc/ssl/certs/ca-certificates.crt");
    let a = args(&params(None, Some(&ca)));
    assert_eq!(a, ["serve", "--host", "127.0.0.1", "--port", "41000", "--layout", "--resource", "--screencast-interval-ms", "100", "--ca-cert", "/etc/ssl/certs/ca-certificates.crt", "--log-level", "warn"]);
    assert_eq!(args(&params(None, None)), ["serve", "--host", "127.0.0.1", "--port", "41000", "--layout", "--resource", "--screencast-interval-ms", "100", "--log-level", "warn"]);
    let joined = a.join(" ");
    assert!(!joined.contains("TOKEN") && !joined.contains("lico:") && !joined.contains("42000") && !joined.contains("stealth") && !joined.contains("font-dir"), "{joined}");
}

#[test]
fn the_first_certificate_bundle_that_is_a_file_wins_and_none_is_none() {
    let only = |name: &'static str| move |p: &Path| p == Path::new(name);
    assert_eq!(find_ca_bundle(&only("/etc/pki/tls/certs/ca-bundle.crt")), Some(PathBuf::from("/etc/pki/tls/certs/ca-bundle.crt")));
    assert_eq!(find_ca_bundle(&|_: &Path| true), Some(PathBuf::from("/etc/ssl/certs/ca-certificates.crt")), "the order of the list decides");
    assert_eq!(find_ca_bundle(&|_: &Path| false), None);
    assert!(CA_BUNDLES.iter().all(|p| p.starts_with("/etc/ssl/") || p.starts_with("/etc/pki/")), "system places only");
}

#[test]
fn the_font_file_names_the_system_fonts_the_korean_directory_and_a_cache_in_the_scratch_directory() {
    let cache = font_cache_dir(Path::new("/s"));
    assert_eq!(cache, PathBuf::from("/s/fc-cache"));
    assert_eq!(fontconfig_path(Path::new("/s")), PathBuf::from("/s/fonts.conf"));
    let with = fontconfig_file(Some(Path::new("/usr/share/fonts/truetype/nanum")), &cache);
    assert_eq!(with, "<?xml version=\"1.0\"?><fontconfig><dir>/usr/share/fonts</dir><dir>/usr/share/fonts/truetype/nanum</dir><cachedir>/s/fc-cache</cachedir></fontconfig>\n");
    let without = fontconfig_file(None, &cache);
    assert_eq!(without, "<?xml version=\"1.0\"?><fontconfig><dir>/usr/share/fonts</dir><cachedir>/s/fc-cache</cachedir></fontconfig>\n");
    let odd = fontconfig_file(Some(Path::new("/a&b/<c>")), Path::new("/x&y"));
    assert!(odd.contains("<dir>/a&amp;b/&lt;c&gt;</dir>") && odd.contains("<cachedir>/x&amp;y</cachedir>"), "{odd}");
}

#[test]
fn the_plan_is_accepted_by_the_sandbox() {
    // the same data, over directories that exist, passes the sandbox's own checks (a plan, no process)
    let dir = std::env::temp_dir().join(format!("lico_browser_profile_{}", lico_util::random::random_hex(6)));
    std::fs::create_dir_all(dir.join("engine")).unwrap();
    std::fs::create_dir_all(dir.join("scratch")).unwrap();
    let p = Params { engine_dir: &dir.join("engine"), font_dir: None, scratch: &dir.join("scratch"), ..params(None, None) };
    let c = confinement(&p, &existing_system_dirs());
    assert!(lico_sandbox::plan(&c, 4, &|q: &Path| Some(if q.is_dir() { lico_sandbox::PathKind::Dir } else { lico_sandbox::PathKind::File })).is_ok());
}
