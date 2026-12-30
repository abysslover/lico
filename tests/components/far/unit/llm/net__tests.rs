use super::*;

const HEADER: &str = "  sl  local_address rem_address   st tx_queue rx_queue tr tm->when retrnsmt   uid  timeout inode\n";

#[test]
fn the_table_gives_listening_sockets_with_their_address_port_inode_and_bind() {
    let text = format!(
        "{HEADER}   0: 0100007F:2CAF 00000000:0000 0A 00000000:00000000 00:00000000 00000000  1000        0 12345 1 0\n\
                     1: 00000000:0016 00000000:0000 0A 00000000:00000000 00:00000000 00000000     0        0 22 1 0\n\
                     2: 0100007F:2CAF 0100007F:9999 01 00000000:00000000 00:00000000 00000000  1000        0 99 1 0\n\
                     3: 0B14000A:1F90 00000000:0000 0A 00000000:00000000 00:00000000 00000000  1000        0 33 1 0\n\
                     bad line\n"
    );
    let got = parse_table(&text, false);
    assert_eq!(got.len(), 3, "the established socket is not a listener, the bad line is skipped");
    assert_eq!((got[0].ip, got[0].port, got[0].inode, got[0].bind), (IpAddr::V4(Ipv4Addr::LOCALHOST), 11439, 12345, Bind::Loopback));
    assert_eq!((got[1].port, got[1].bind), (22, Bind::All));
    assert_eq!((got[2].ip, got[2].port, got[2].bind), (IpAddr::V4(Ipv4Addr::new(10, 0, 20, 11)), 8080, Bind::Address));
}

#[test]
fn the_ipv6_table_reads_its_four_words_and_knows_loopback_the_wildcard_and_the_mapped_forms() {
    let row = |addr: &str, port: &str, inode: u64| format!("   0: {addr}:{port} 00000000000000000000000000000000:0000 0A 00000000:00000000 00:00000000 00000000  1000        0 {inode} 1 0\n");
    let text = format!(
        "{HEADER}{}{}{}{}",
        row("00000000000000000000000001000000", "2CAF", 1),
        row("00000000000000000000000000000000", "1F90", 2),
        row("0000000000000000FFFF00000100007F", "0050", 3),
        row("B80D0120000000000000000001000000", "0051", 4)
    );
    let got = parse_table(&text, true);
    assert_eq!(got.len(), 4);
    assert_eq!((got[0].ip, got[0].bind), (IpAddr::V6(Ipv6Addr::LOCALHOST), Bind::Loopback));
    assert_eq!((got[1].ip, got[1].bind), (IpAddr::V6(Ipv6Addr::UNSPECIFIED), Bind::All));
    assert_eq!(got[2].bind, Bind::Loopback, "::ffff:127.0.0.1");
    assert_eq!((got[3].ip, got[3].bind), (IpAddr::V6("2001:db8::1".parse().unwrap()), Bind::Address));
}

#[test]
fn the_probe_address_is_always_the_machines_own() {
    let l = |ip: &str, bind| Listener { ip: ip.parse().unwrap(), port: 80, inode: 1, bind };
    assert_eq!(l("0.0.0.0", Bind::All).target(), "127.0.0.1:80".parse().unwrap());
    assert_eq!(l("127.0.0.2", Bind::Loopback).target(), "127.0.0.1:80".parse().unwrap());
    assert_eq!(l("::", Bind::All).target(), "[::1]:80".parse().unwrap());
    assert_eq!(l("10.0.20.11", Bind::Address).target(), "10.0.20.11:80".parse().unwrap(), "a bind to one interface is reached there");
}

#[test]
fn the_owners_are_the_inodes_of_readable_fd_folders_and_a_folder_nobody_may_read_is_skipped() {
    let root = std::env::temp_dir().join(format!("lico-llm-net-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    for (pid, comm, inodes) in [("100", "llama-server", vec![11u64, 12]), ("200", "other-user", vec![33])] {
        let fd = root.join(pid).join("fd");
        std::fs::create_dir_all(&fd).unwrap();
        std::fs::write(root.join(pid).join("comm"), format!("{comm}\n")).unwrap();
        for (i, inode) in inodes.iter().enumerate() {
            lico_os::unix::fs::symlink(format!("socket:[{inode}]"), fd.join(format!("{}", 3 + i))).unwrap();
        }
    }
    lico_os::unix::fs::symlink("/dev/null", root.join("100/fd/9")).unwrap();
    std::fs::create_dir_all(root.join("net")).unwrap();
    std::fs::set_permissions(root.join("200/fd"), lico_os::unix::fs::PermissionsExt::from_mode(0)).unwrap();
    let got = owners(&root);
    assert_eq!(got.get(&11).map(String::as_str), Some("llama-server"));
    assert_eq!(got.get(&12).map(String::as_str), Some("llama-server"));
    assert!(!got.contains_key(&33), "the fd folder of the other process could not be read");
    std::fs::set_permissions(root.join("200/fd"), lico_os::unix::fs::PermissionsExt::from_mode(0o700)).unwrap();
    assert!(listeners(&root).is_none(), "no table: unknown, not empty");
    let _ = std::fs::remove_dir_all(&root);
}
