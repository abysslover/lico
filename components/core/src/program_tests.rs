//! The port of the programs of a provider session (M28-P07a): the choice of the program by kind and by link, and the replacement in the list. The two adapters are not started here;
//! what each does with a session is tested with the host's own tests that send, answer and start through the port.

use super::*;
use crate::session::Session;

/// A program that only has a name.
struct Named(&'static str);

impl Program for Named {
    fn kind(&self) -> &'static str {
        self.0
    }
    fn note(&self, _: &mut Session, _: &str) {}
    fn send_input(&self, _: &mut Session, _: &str, _: &str, _: Option<Picture>) -> Reply {
        Ok(())
    }
    fn answer(&self, _: &mut Session, _: i64, _: bool) -> Reply {
        Ok(())
    }
    fn start(&self, _: &Opaque, _: &Arc<Mutex<Session>>, _: Option<String>) -> Reply {
        Ok(())
    }
    fn resume(&self, _: &Opaque, _: &Arc<Mutex<Session>>) -> Reply {
        Ok(())
    }
    fn restart_after_change(&self, _: &Opaque, _: &Arc<Mutex<Session>>) -> Reply {
        Ok(())
    }
}

fn kinds(all: &[Arc<dyn Program>]) -> Vec<&'static str> {
    all.iter().map(|p| p.kind()).collect()
}

fn session() -> Session {
    Session::new("s0000000000000001".into(), false, &std::env::temp_dir(), 8, 8)
}

#[test]
fn claude_is_claude_and_every_other_kind_is_codex() {
    let both: Vec<Arc<dyn Program>> = vec![Arc::new(Named("claude")), Arc::new(Named("codex"))];
    assert_eq!(pick(&both, "claude").unwrap().kind(), "claude");
    assert_eq!(pick(&both, "codex").unwrap().kind(), "codex");
    for other in ["agy", "local", "", "Claude"] {
        assert_eq!(pick(&both, other).unwrap().kind(), "codex", "{other:?}");
    }
}

#[test]
fn a_kind_that_is_not_in_the_list_is_none() {
    let only_claude: Vec<Arc<dyn Program>> = vec![Arc::new(Named("claude"))];
    assert!(pick(&only_claude, "codex").is_none());
    assert!(pick(&[], "claude").is_none());
}

#[test]
fn a_program_of_the_same_kind_takes_the_place_of_the_one_before_and_no_other_changes() {
    let mut all: Vec<Arc<dyn Program>> = vec![Arc::new(Named("claude")), Arc::new(Named("codex"))];
    let before = Arc::as_ptr(&all[1]);
    put(&mut all, Arc::new(Named("claude")));
    assert_eq!(kinds(&all), ["codex", "claude"]);
    assert_eq!(Arc::as_ptr(&all[0]), before, "the other kind is the same program");
    put(&mut all, Arc::new(Named("claude")));
    assert_eq!(all.len(), 2, "never two of a kind");
}

fn both() -> Vec<Arc<dyn Program>> {
    vec![Arc::new(Named("claude")), Arc::new(Named("codex"))]
}

#[test]
fn the_program_of_a_kind_is_the_one_registered_for_it_and_any_other_kind_is_codexs() {
    with_programs(both(), || {
        assert_eq!(of_kind("claude").kind(), "claude");
        assert_eq!(of_kind("codex").kind(), "codex");
        assert_eq!(of_kind("agy").kind(), "codex");
    });
}

#[test]
fn the_program_of_a_session_is_the_one_that_holds_its_link_and_codex_is_looked_at_first() {
    with_programs(both(), || {
        let mut s = session();
        assert!(of_link(&s).is_none(), "a session with no link has no program");
        assert!(!takes_picture(&s));
        s.claude = Some(Box::new(0u8));
        assert_eq!(of_link(&s).unwrap().kind(), "claude");
        assert!(takes_picture(&s), "only a Claude session takes a picture");
        s.codex = Some(Box::new(0u8));
        assert_eq!(of_link(&s).unwrap().kind(), "codex", "the order the host always had");
        s.claude = None;
        assert!(!takes_picture(&s));
    });
}

#[test]
fn the_handle_of_the_shared_state_is_the_same_value() {
    let shared = Arc::new(7u32);
    let handle = handle(&shared);
    assert_eq!(*handle.downcast::<u32>().unwrap(), 7);
    assert_eq!(Arc::strong_count(&shared), 1, "the handle was consumed by the downcast: no copy is left behind");
}
