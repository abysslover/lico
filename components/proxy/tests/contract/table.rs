//! The contract tests of `lico-proxy`, first part: the constants, the address table, the host rules, the listener, CONNECT and the policy.

use lico_proxy::*;
use std::io::{Read, Write};
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr, TcpStream};
use std::sync::atomic::Ordering;
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

use crate::common::*;

// ---- constants, the table, the host rules --------------------------------------------------------------------------------------------------------

#[test]
fn the_limits_are_named_constants_with_the_values_the_spec_gives() {
    assert_eq!((DEFAULT_MAX_CONNECTIONS, MAX_HEAD, MAX_HEADERS, MAX_BODY, MAX_HOST), (16, 16 * 1024, 100, 16 << 20, 253));
    assert_eq!((DEFAULT_CONNECT, DEFAULT_RESOLVE, DEFAULT_IDLE, DEFAULT_TOTAL, DEFAULT_MAX_BYTES), (Duration::from_secs(10), Duration::from_secs(5), Duration::from_secs(60), Duration::from_secs(300), 256 << 20));
    assert_eq!(PUBLIC_PORTS, [80, 443, 8080, 8443]);
    let c = Config::default();
    assert_eq!((c.max_connections, c.limits.max_body, c.policy.allow_loopback, c.token.is_none()), (DEFAULT_MAX_CONNECTIONS, MAX_BODY, false, true));
}

#[test]
fn every_range_of_the_address_table_has_its_class_and_only_public_is_allowed() {
    use Class::*;
    let v4 = |s: &str| IpAddr::V4(s.parse().unwrap());
    let v6 = |s: &str| IpAddr::V6(s.parse::<Ipv6Addr>().unwrap());
    let rows: Vec<(IpAddr, Class)> = vec![
        (v4("0.0.0.0"), Unspecified), (v4("0.1.2.3"), Unspecified), (v4("10.0.0.1"), Private), (v4("10.255.255.255"), Private), (v4("100.64.0.1"), Shared), (v4("100.127.255.255"), Shared),
        (v4("100.128.0.1"), Public), (v4("127.0.0.1"), Loopback), (v4("127.255.255.254"), Loopback), (v4("169.254.169.254"), LinkLocal), (v4("169.254.0.1"), LinkLocal),
        (v4("172.15.255.255"), Public), (v4("172.16.0.1"), Private), (v4("172.31.255.255"), Private), (v4("172.32.0.1"), Public), (v4("192.0.0.8"), Reserved), (v4("192.0.2.1"), Documentation),
        (v4("192.88.99.1"), Reserved), (v4("192.168.0.1"), Private), (v4("192.169.0.1"), Public), (v4("198.18.0.1"), Benchmark), (v4("198.19.255.255"), Benchmark), (v4("198.20.0.1"), Public),
        (v4("198.51.100.7"), Documentation), (v4("203.0.113.9"), Documentation), (v4("224.0.0.1"), Multicast), (v4("239.255.255.255"), Multicast), (v4("240.0.0.1"), Reserved),
        (v4("255.255.255.254"), Reserved), (v4("255.255.255.255"), Broadcast), (v4("93.184.216.34"), Public), (v4("8.8.8.8"), Public), (v4("1.1.1.1"), Public),
        (v6("::"), Unspecified), (v6("::1"), Loopback), (v6("::ffff:127.0.0.1"), Loopback), (v6("::ffff:10.1.2.3"), Private), (v6("::ffff:169.254.169.254"), LinkLocal), (v6("::ffff:8.8.8.8"), Public),
        (v6("64:ff9b::7f00:1"), Loopback), (v6("64:ff9b::a00:1"), Private), (v6("64:ff9b::808:808"), Public), (v6("64:ff9b:1::1"), Reserved), (v6("2002:7f00:1::1"), Loopback),
        (v6("2002:c0a8:101::1"), Private), (v6("2002:808:808::1"), Public), (v6("::7f00:1"), Reserved), (v6("::2"), Reserved), (v6("fc00::1"), Private), (v6("fdff::1"), Private),
        (v6("fec0::1"), Private), (v6("fe80::1"), LinkLocal), (v6("febf::1"), LinkLocal), (v6("ff02::1"), Multicast), (v6("ff0e::1"), Multicast), (v6("ff00::1"), Multicast), (v6("ffff::1"), Multicast), (v6("2001::1"), Reserved), (v6("2001:db8::1"), Documentation),
        (v6("2001:2::1"), Reserved), (v6("100::1"), Reserved), (v6("2606:4700::1111"), Public), (v6("2a00:1450::1"), Public), (v6("4000::1"), Reserved), (v6("1::1"), Reserved),
    ];
    for (ip, want) in rows {
        assert_eq!(classify(ip), want, "{ip}");
        let default = Policy::default();
        let opted = Policy { allow_loopback: true, only_loopback: false };
        let only = Policy { allow_loopback: true, only_loopback: true };
        assert_eq!(only.allows(want), want == Loopback, "{ip}: the loopback-only mode allows loopback and NOTHING else, not even public");
        assert_eq!(default.allows(want), want == Public, "{ip}: by default only public is allowed");
        assert_eq!(opted.allows(want), want == Public || want == Loopback, "{ip}: the opt-in adds loopback and nothing else");
    }
}

#[test]
fn a_host_is_checked_before_any_lookup() {
    assert_eq!(check_host("Example.COM"), Ok(Host::Name("example.com".into())));
    assert_eq!(check_host("example.com."), Ok(Host::Name("example.com".into())), "one trailing dot is the same name");
    assert_eq!(check_host("a_b.example"), Ok(Host::Name("a_b.example".into())));
    assert_eq!(check_host("1a.example"), Ok(Host::Name("1a.example".into())), "a name with a digit label is still a name");
    assert_eq!(check_host("0xdeadbeef.com"), Ok(Host::Name("0xdeadbeef.com".into())));
    assert_eq!(check_host("localhost"), Ok(Host::Name("localhost".into())));
    assert_eq!(check_host("1.2.3.4"), Ok(Host::Ip(IpAddr::V4(Ipv4Addr::new(1, 2, 3, 4)))));
    assert_eq!(check_host("2001:db8::1"), Ok(Host::Ip("2001:db8::1".parse().unwrap())));
    assert_eq!(check_host("::ffff:1.2.3.4"), Ok(Host::Ip("::ffff:1.2.3.4".parse().unwrap())));
    for tricky in ["127.1", "2130706433", "0x7f.0.0.1", "0177.0.0.1", "1.2.3", "1.2.3.4.5", "1.2.3.256", "0x7f000001", "010.1.1.1.", "1", "0", "0x", "0x.1", "0X.0X.0X.0X"] {
        assert_eq!(check_host(tricky), Err(HostError::Numeric), "{tricky}: the system lookup would read it as an address");
    }
    assert_eq!(check_host("한글.test"), Err(HostError::NonAscii));
    assert_eq!(check_host(&"a".repeat(254)), Err(HostError::TooLong));
    assert!(check_host(&format!("{}.com", "a".repeat(60))).is_ok());
    assert!(check_host(&format!("{}.com", "a".repeat(63))).is_ok(), "a label of 63 is the longest");
    assert_eq!(check_host(&format!("{}.com", "a".repeat(64))), Err(HostError::Invalid), "64 is one too many");
    assert_eq!(check_host(""), Err(HostError::Empty));
    for bad in ["a b", "a/b", "a\\b", "a@b", "a:b", "a\u{7}b", "-.", "a..b", ".a", "a,b", "a;b", "a<b"] {
        assert_eq!(check_host(bad), Err(HostError::Invalid), "{bad:?}");
    }
}

#[test]
fn a_deadline_returns_the_answer_in_time_and_gives_up_on_a_slow_one() {
    assert_eq!(with_deadline(Duration::from_secs(2), || 7), Some(7));
    let t = Instant::now();
    assert_eq!(with_deadline(Duration::from_millis(100), || {
        thread::sleep(Duration::from_millis(1500));
        7
    }), None);
    assert!(t.elapsed() < Duration::from_secs(1));
    assert_eq!(StdResolver.resolve("127.0.0.1", SEC).unwrap(), vec![LOOP], "an address literal needs no lookup");
}

// ---- the listener, CONNECT and the policy ----------------------------------------------------------------------------------------------------------

#[test]
fn it_listens_on_loopback_with_an_ephemeral_port() {
    let r = rig(config(), None);
    assert!(r.proxy.addr().ip().is_loopback() && r.proxy.addr().port() != 0);
}

#[test]
fn a_connect_to_a_name_that_resolves_to_a_public_address_is_a_tunnel_of_raw_bytes() {
    let r = rig(config(), None);
    let mut s = TcpStream::connect(r.proxy.addr()).unwrap();
    s.set_read_timeout(Some(Duration::from_secs(3))).unwrap();
    s.write_all(b"CONNECT public.test:443 HTTP/1.1\r\nHost: public.test:443\r\n\r\n").unwrap();
    let mut head = vec![0u8; 39];
    s.read_exact(&mut head).unwrap();
    assert_eq!(&head[..], b"HTTP/1.1 200 Connection Established\r\n\r\n");
    s.write_all(b"\x16\x03\x01 raw bytes that are not HTTP").unwrap();
    let mut echoed = vec![0u8; 31];
    s.read_exact(&mut echoed).unwrap();
    assert_eq!(&echoed[..], b"\x16\x03\x01 raw bytes that are not HTTP");
    assert_eq!(r.resolver.count(), 1, "resolved once");
    assert_eq!(*r.connector.seen.lock().unwrap(), vec![(PUBLIC_A, 443)], "the connection went to the address that was checked");
}

#[test]
fn what_is_not_public_is_refused_with_a_403_and_nothing_reaches_the_origin() {
    for host in ["local.test:443", "private.test:443", "metadata.test:80", "mixed.test:443", "mapped.test:443", "mapped10.test:443", "127.0.0.1:443", "[::1]:443", "10.1.2.3:443", "[::ffff:127.0.0.1]:443", "169.254.169.254:80", "192.168.1.1:80", "0.0.0.0:80"] {
        let r = rig(config(), None);
        let resp = talk(r.proxy.addr(), format!("CONNECT {host} HTTP/1.1\r\nHost: {host}\r\n\r\n").as_bytes());
        assert_eq!(status(&resp), 403, "{host}");
        assert_eq!(r.origin.conns.load(Ordering::SeqCst), 0, "{host}");
        assert!(r.connector.seen.lock().unwrap().is_empty(), "{host}: not even a connect was tried");
    }
}

#[test]
fn the_opt_in_opens_loopback_and_nothing_else() {
    let r = rig(loopback_ok(), None);
    for (host, allowed) in [("local.test:3000", true), ("127.0.0.1:3000", true), ("[::1]:3000", true), ("mapped.test:3000", true), ("private.test:3000", false), ("metadata.test:3000", false), ("mapped10.test:3000", false), ("mixed.test:443", false), ("192.168.1.1:3000", false), ("[fe80::1]:3000", false)] {
        let mut s = TcpStream::connect(r.proxy.addr()).unwrap();
        s.set_read_timeout(Some(Duration::from_secs(3))).unwrap();
        s.write_all(format!("CONNECT {host} HTTP/1.1\r\n\r\n").as_bytes()).unwrap();
        let mut buf = [0u8; 64];
        let n = s.read(&mut buf).unwrap();
        assert_eq!(status(&buf[..n]), if allowed { 200 } else { 403 }, "{host}");
    }
}

#[test]
fn public_destinations_have_four_ports_and_a_loopback_destination_any() {
    let r = rig(loopback_ok(), None);
    for (host, want) in [("public.test:80", 200), ("public.test:443", 200), ("public.test:8080", 200), ("public.test:8443", 200), ("public.test:25", 403), ("public.test:22", 403), ("public.test:3000", 403), ("public.test:65535", 403), ("local.test:25", 200)] {
        let mut s = TcpStream::connect(r.proxy.addr()).unwrap();
        s.set_read_timeout(Some(Duration::from_secs(3))).unwrap();
        s.write_all(format!("CONNECT {host} HTTP/1.1\r\n\r\n").as_bytes()).unwrap();
        let mut buf = [0u8; 64];
        let n = s.read(&mut buf).unwrap();
        assert_eq!(status(&buf[..n]), want, "{host}");
    }
    let resp = talk(r.proxy.addr(), b"GET http://public.test:25/ HTTP/1.1\r\nHost: public.test:25\r\n\r\n");
    assert_eq!(status(&resp), 403, "plain http obeys the same ports");
}

#[test]
fn a_name_is_resolved_once_and_a_second_answer_is_never_seen() {
    let r = rig(config(), Some(ok_reply()));
    let resp = talk(r.proxy.addr(), &get("rebind.test", ""));
    assert_eq!(status(&resp), 200);
    assert_eq!(r.resolver.count(), 1, "one lookup for the connection");
    assert_eq!(*r.connector.seen.lock().unwrap(), vec![(PUBLIC_A, 80)]);
    let resp = talk(r.proxy.addr(), &get("rebind.test", ""));
    assert_eq!(status(&resp), 403, "the next connection looks again, and the answer is now loopback");
    assert_eq!(r.connector.seen.lock().unwrap().len(), 1);
}

#[test]
fn numeric_forms_and_odd_hosts_are_refused_before_the_resolver_is_asked() {
    let r = rig(config(), Some(ok_reply()));
    for host in ["127.1", "2130706433", "0x7f.0.0.1", "0177.0.0.1", "1.2.3", "한글.test"] {
        let resp = talk(r.proxy.addr(), format!("GET http://{host}/ HTTP/1.1\r\nHost: {host}\r\n\r\n").as_bytes());
        assert_eq!(status(&resp), 400, "{host}");
    }
    assert_eq!(r.resolver.count(), 0);
    assert_eq!(r.origin.conns.load(Ordering::SeqCst), 0);
}

#[test]
fn a_name_that_does_not_resolve_or_cannot_be_reached_is_a_502() {
    let r = rig(config(), Some(ok_reply()));
    assert_eq!(status(&talk(r.proxy.addr(), &get("nowhere.test", ""))), 502);
    let o = origin(Some(ok_reply()));
    let resolver = Arc::new(FakeResolver::default().with("public.test", vec![vec![PUBLIC_A]]));
    let connector = Arc::new(FakeConnector { to: o.addr, seen: Mutex::new(Vec::new()), fail: true });
    let p = Proxy::start(config(), resolver, connector).unwrap();
    assert_eq!(status(&talk(p.addr(), &get("public.test", ""))), 502);
}

#[test]
fn a_slow_resolver_is_given_up_on_at_the_deadline() {
    let mut cfg = config();
    cfg.limits.resolve = Duration::from_millis(200);
    let r = rig(cfg, Some(ok_reply()));
    *r.resolver.delay.lock().unwrap() = Duration::from_millis(1500);
    let t = Instant::now();
    assert_eq!(status(&talk(r.proxy.addr(), &get("public.test", ""))), 504);
    assert!(t.elapsed() < Duration::from_millis(1200), "{:?}", t.elapsed());
}
