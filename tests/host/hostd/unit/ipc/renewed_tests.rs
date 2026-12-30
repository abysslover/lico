use super::*;

#[test]
fn the_new_conversation_goes_on_with_the_model_the_session_ran_on() {
    for provider in ["claude", "codex"] {
        let mut s = Session::new("s8a8a8a8a".into(), false, &std::env::temp_dir(), 500, 20);
        (s.provider, s.model) = (provider, Some("big-1".into()));
        keep_model(&mut s);
        assert_eq!(s.settings.model.as_deref(), Some("big-1"), "{provider}: what the start and every turn carry");
        s.model = Some("small".into());
        keep_model(&mut s);
        assert_eq!(s.settings.model.as_deref(), Some("big-1"), "{provider}: the choice of the person stays");
    }
}
