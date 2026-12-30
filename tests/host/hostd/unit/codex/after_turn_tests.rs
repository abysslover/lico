use super::*;

#[test]
fn words_that_a_program_took_are_the_models_when_they_stand_in_the_conversation() {
    let w = crate::test_shared::world(&[crate::test_shared::ONE]);
    w.with(crate::test_shared::ONE, |s| {
        let (a, b) = std::io::pipe().unwrap();
        let mut link = super::super::served::link(std::sync::mpsc::sync_channel(8).0, lico_procs::pipes(b, a).0, None, "/w".into());
        link.active_turn = Some("t1".into());
        for id in ["c0", "c1", "c2"] {
            link.commands.started(id, id, 5);
        }
        link.commands.answered();
        link.commands.turn_over(true);
        let tell = |link: &mut Link, id: &str| {
            link.commands.ended(id, Some(0), "", false);
            link.commands.to_tell(|| id.into()).unwrap()
        };
        let (one, two, three) = (tell(&mut link, "c0"), tell(&mut link, "c1"), tell(&mut link, "c2"));
        steered(&mut link, one.0, one.1.clone());
        steered(&mut link, two.0, two.1.clone());
        s.codex = Some(Box::new(link));
        heard(s, &json!({"type": "userMessage", "content": [{"type": "text", "text": format!("[from lico]\n{}", one.1)}]}));
        over(s, "interrupted");
        let link = codex_mut(&mut s.codex).unwrap();
        assert_eq!(link.commands.to_tell(|| "again".into()).map(|(_, words)| words), Some(two.1), "the one that was not heard");
        steered(link, three.0, three.1.clone());
        assert_eq!(link.commands.to_tell(|| "late".into()).map(|(_, words)| words), Some(three.1), "the turn was over before the program said yes");
    });
}
