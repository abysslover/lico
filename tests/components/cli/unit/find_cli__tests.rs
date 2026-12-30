use super::*;

#[test]
fn the_words_come_as_they_are_typed_and_the_limit_and_the_page_once_each() {
    assert_eq!(request(&["the", "cache"]).unwrap(), json!({"op": "find.words", "query": "the cache"}));
    assert_eq!(request(&["--limit", "5", "cache", "--after", "claude:abc"]).unwrap(), json!({"op": "find.words", "query": "cache", "limit": 5, "after": "claude:abc"}));
    assert_eq!(request(&["--ssh-host", "gpu-box", "cache"]).unwrap(), json!({"op": "find.words", "query": "cache", "ssh_host": "gpu-box"}), "the chats kept on that computer");
    for bad in [&[][..], &["a", "--ssh-host"], &["a", "--ssh-host", "x", "--ssh-host", "y"], &["--limit", "5"], &["a", "--limit"], &["a", "--limit", "x"], &["a", "--limit", "1", "--limit", "2"], &["a", "--after", "x", "--after", "y"], &["a", "--kind", "chats"], &["a", "--after"]] {
        assert_eq!(request(bad), Err("usage"), "{bad:?}");
    }
}

#[test]
fn a_sort_is_one_of_three_words_and_more_than_one_may_be_asked_for() {
    assert_eq!(request(&["the", "cache", "--sort", "sub"]).unwrap(), json!({"op": "find.words", "query": "the cache", "sorts": ["sub"]}));
    assert_eq!(request(&["--sort", "between", "cache", "--sort", "main", "--sort", "between"]).unwrap(), json!({"op": "find.words", "query": "cache", "sorts": ["between", "main"]}), "a sort named twice is one");
    for bad in [&["a", "--sort"][..], &["a", "--sort", "all"], &["a", "--sort", "main,sub"], &["a", "--sort", ""], &["--sort", "main"]] {
        assert_eq!(request(bad), Err("usage"), "{bad:?}");
    }
}
