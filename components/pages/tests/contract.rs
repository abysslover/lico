//! The contract of `lico-pages`, through the public names only: the bounds, what is kept and in what order, what is refused, how the file is
//! written and when it is read, and that two writers never lose a page.

use lico_pages::{forget, load, remember, strip_fragment, Page, FILE, MAX_FILE, MAX_PAGES, MAX_TITLE};
use std::os::unix::fs::{symlink, PermissionsExt};
use std::path::{Path, PathBuf};

fn state(name: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("lico_pages_contract_{name}_{}", lico_util::random::random_hex(6)));
    std::fs::create_dir_all(&d).unwrap();
    d
}

extern "C" {
    fn umask(mask: u32) -> u32;
}

fn put(dir: &Path, text: &str, mode: u32) {
    let file = dir.join(FILE);
    std::fs::write(&file, text).unwrap();
    std::fs::set_permissions(&file, std::fs::Permissions::from_mode(mode)).unwrap();
}

#[test]
fn the_names_and_the_bounds_are_these() {
    assert_eq!((FILE, MAX_PAGES, MAX_FILE, MAX_TITLE), ("browser_pages.json", 100, 64 * 1024, 200));
    assert_eq!(strip_fragment("https://a.test/p?q=1#top"), "https://a.test/p?q=1");
    assert_eq!(strip_fragment("https://a.test/"), "https://a.test/");
}

#[test]
fn a_page_goes_to_the_front_without_its_fragment_and_an_address_is_one_entry() {
    let dir = state("order");
    assert_eq!(load(&dir), Vec::<Page>::new());
    remember(&dir, "https://a.test/#one", "A", 10).unwrap();
    remember(&dir, "https://b.test/", "B", 20).unwrap();
    remember(&dir, "https://a.test/#two", "A again", 30).unwrap();
    let pages = load(&dir);
    assert_eq!(std::fs::read_to_string(dir.join(FILE)).unwrap().matches("https://a.test/").count(), 1, "the file itself holds the address once");
    let seen: Vec<(&str, &str, u64)> = pages.iter().map(|p| (p.address.as_str(), p.title.as_str(), p.time)).collect();
    assert_eq!(seen, vec![("https://a.test/", "A again", 30), ("https://b.test/", "B", 20)]);
}

#[test]
fn only_the_newest_hundred_are_kept_and_a_title_is_cleaned_and_cut() {
    let dir = state("bounds");
    for n in 0..MAX_PAGES + 20 {
        remember(&dir, &format!("https://site{n}.test/"), "t", n as u64).unwrap();
    }
    let pages = load(&dir);
    assert_eq!(pages.len(), MAX_PAGES);
    assert_eq!(pages[0].address, format!("https://site{}.test/", MAX_PAGES + 19), "the newest first");
    assert_eq!(pages[MAX_PAGES - 1].address, "https://site20.test/", "the oldest twenty went");
    remember(&dir, "https://t.test/", &format!("a\tb\n  c{}", "x".repeat(300)), 1).unwrap();
    let title = &load(&dir)[0].title;
    assert!(title.starts_with("a b c") && title.chars().count() == MAX_TITLE, "controls become one space and the title is cut at {MAX_TITLE}: {title:?}");
}

#[test]
fn an_address_that_is_no_web_address_or_carries_a_secret_by_name_is_refused_and_leaves_no_file() {
    let dir = state("refused");
    for bad in ["ftp://a.test/", "javascript:alert(1)", "https://user:pw@a.test/", "a.test", ""] {
        assert_eq!(remember(&dir, bad, "t", 1), Err("bad_address"), "{bad}");
    }
    for secret in ["https://a.test/?token=1", "https://a.test/?a=1&to%6Ben=2", "https://a.test/app;jsessionid=9", "https://a.test/?accessToken=x", "https://a.test/?x-amz-signature=1"] {
        assert_eq!(remember(&dir, secret, "t", 1), Err("secret_address"), "{secret}");
    }
    remember(&dir, "https://a.test/?keyword=1&author=2&zipcode=3", "t", 1).expect("names that only look like secrets are kept");
    std::fs::remove_file(dir.join(FILE)).unwrap();
    assert_eq!(std::fs::read_dir(&dir).unwrap().count(), 0, "nothing else was left in the folder");
}

#[test]
fn the_file_is_owner_only_and_is_read_only_when_it_is_safe() {
    let dir = state("safe");
    let before = unsafe { umask(0o022) }; // the shell's own mask would hide a file that was made wider than 0600
    remember(&dir, "https://a.test/", "A", 1).unwrap();
    unsafe { umask(before) };
    assert_eq!(std::fs::metadata(dir.join(FILE)).unwrap().permissions().mode() & 0o777, 0o600);
    let text = std::fs::read_to_string(dir.join(FILE)).unwrap();
    assert_eq!(load(&dir).len(), 1);
    put(&dir, &text, 0o644);
    assert_eq!(load(&dir), vec![], "readable by others: not read");
    put(&dir, &text, 0o660);
    assert_eq!(load(&dir), vec![], "readable by the group: not read");
    put(&dir, &format!("{text}{}", " ".repeat(MAX_FILE as usize)), 0o600);
    assert_eq!(load(&dir), vec![], "over the bound: not read");
    put(&dir, "not json", 0o600);
    assert_eq!(load(&dir), vec![], "damaged: empty and no error");
    put(&dir, r#"{"v":2,"pages":[{"address":"https://a.test/","title":"A","time":1}]}"#, 0o600);
    assert_eq!(load(&dir), vec![], "another version: not read");
}

#[test]
fn a_link_is_never_read_and_what_an_older_run_wrote_is_cleaned_on_reading() {
    let dir = state("link");
    let real = dir.join("elsewhere.json");
    std::fs::write(&real, r#"{"v":1,"pages":[{"address":"https://a.test/","title":"A","time":1}]}"#).unwrap();
    std::fs::set_permissions(&real, std::fs::Permissions::from_mode(0o600)).unwrap();
    symlink(&real, dir.join(FILE)).unwrap();
    assert_eq!(load(&dir), vec![], "a link is not followed");
    std::fs::remove_file(dir.join(FILE)).unwrap();
    put(&dir, r#"{"v":1,"pages":[{"address":"https://a.test/?token=1","title":"S","time":3},{"address":"https://b.test/#frag","title":"B","time":2},{"address":"https://b.test/","title":"B2","time":1}]}"#, 0o600);
    let pages = load(&dir);
    assert_eq!(pages.iter().map(|p| (p.address.as_str(), p.title.as_str())).collect::<Vec<_>>(), vec![("https://b.test/", "B")], "a secret is hidden, a fragment cut, a repeated address once");
}

#[test]
fn forget_says_how_many_and_removes_the_file() {
    let dir = state("forget");
    assert_eq!(forget(&dir), 0);
    remember(&dir, "https://a.test/", "A", 1).unwrap();
    remember(&dir, "https://b.test/", "B", 2).unwrap();
    assert_eq!(forget(&dir), 2);
    assert!(!dir.join(FILE).exists());
    put(&dir, "damaged", 0o600);
    assert_eq!(forget(&dir), 0);
    assert!(!dir.join(FILE).exists(), "a damaged file goes too");
}

#[test]
fn writers_on_several_threads_lose_no_page() {
    let dir = state("threads");
    let handles: Vec<_> = (0..8)
        .map(|t| {
            let dir = dir.clone();
            std::thread::spawn(move || {
                for n in 0..5 {
                    remember(&dir, &format!("https://t{t}n{n}.test/"), "t", (t * 10 + n) as u64).unwrap();
                }
            })
        })
        .collect();
    for h in handles {
        h.join().unwrap();
    }
    let mut seen: Vec<String> = load(&dir).into_iter().map(|p| p.address).collect();
    seen.sort();
    seen.dedup();
    assert_eq!(seen.len(), 40, "every one of the 40 pages is there once");
}
