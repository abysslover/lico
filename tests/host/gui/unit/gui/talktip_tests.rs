use super::*;
use crate::gui::scroll_oracle::app;

const W: usize = 1600;
const H: usize = 900;

fn chat(session: &str, title: &str) -> ChatEntry {
    ChatEntry {
        provider: "claude".into(), provider_session: session.into(), account: Some("a1".into()), account_label: None, ssh_host: None, cwd: None, global: false,
        title: title.into(), updated_at: 1, open_session: None, open_state: None, running_elsewhere: false, subagents: 0, deleted: false, archived: false,
    }
}

fn window() -> (App, Vec<u32>) {
    let mut a = app(1.0, false);
    a.ui.sidebar.tab = 1;
    a.ui.sidebar.chats.items = vec![chat("p1", "Fix the picture that is pasted into the note and say why it was refused before"), chat("p2", "Short")];
    a.ui.sidebar.chats.total = 2;
    let mut buf = vec![0u32; W * H];
    assert!(a.compose(&mut buf, W, H, 0).is_some());
    (a, buf)
}

fn reply(session: &str, said: Value) -> Value {
    json!({"ok": 1, "items": [{"provider": "claude", "account": "a1", "provider_session": session, "said": said}]})
}

#[test]
fn the_box_has_the_whole_title_and_then_the_last_words_of_both_as_they_were_said() {
    let (mut a, mut buf) = window();
    let title = a.ui.sidebar.chats.entries_geom[0].card.layout.title;
    assert!(a.ui.sidebar.chats.entries_geom[0].card.title_shown.ends_with('…'), "the card has what fits");
    a.ui.mouse = (f64::from(title[0] + 4.0), f64::from((title[1] + title[3]) * 0.5));
    a.hover_tip_moved();
    let name = a.talk_under_pointer().unwrap().to_string();
    let lines = |a: &mut App, buf: &mut [u32]| { assert!(a.compose(buf, W, H, 1).is_some()); a.hover_tip_json()["lines"].as_array().unwrap().iter().map(|l| l.as_str().unwrap().to_string()).collect::<Vec<_>>() };
    assert_eq!(lines(&mut a, &mut buf).join(" "), "Fix the picture that is pasted into the note and say why it was refused before", "nothing is known of it yet");
    a.talk_told(&name, &reply("p1", json!([{"person": true, "text": "Forward"}, {"person": false, "text": "word ".repeat(300)}])));
    let all = lines(&mut a, &mut buf);
    assert_eq!(all[2], "You: Forward");
    assert!(all[3].starts_with("Claude: word") && all.len() == 3 + AGENT && all.last().unwrap().ends_with('…'), "{all:?}");
    assert!(all.iter().all(|l| lico_gui_primitives::controls::wrap_cols(l, COLS + 1).len() == 1), "no line is wider than the box");
    a.talk_told(&name, &json!({"ok": 0, "error": "bad_request"}));
    assert_eq!(lines(&mut a, &mut buf), all, "what is known stays when an answer fails");
    a.talk_told("claude|a1|p2", &reply("p1", json!([{"person": true, "text": "of another"}])));
    assert_eq!(lines(&mut a, &mut buf), all, "an answer is for the conversation it names");
}

#[test]
fn a_card_that_is_put_away_or_gone_says_so_in_its_box() {
    let (a, _) = window();
    let line = |change: fn(&mut ChatEntry)| { let mut it = chat("p9", "T"); change(&mut it); a.talk_lines(&it).into_iter().map(|l| l.1).collect::<Vec<_>>() };
    assert_eq!(line(|_| {}), ["T"]);
    assert_eq!(line(|it| { it.archived = true; it.updated_at = 0; }), ["T", "Archived: a click opens it to be read"]);
    let exact = super::super::chatcard::exact_time_local(1_798_240_663).unwrap();
    assert_eq!(
        line(|it| { it.archived = true; it.updated_at = 1_798_240_663; }),
        ["T", "Archived: a click opens it to be read", &format!("Last spoken: {exact}")]
    );
    {
        let _korean = lico_gui_primitives::lang::scoped(lico_gui_primitives::lang::Lang::Korean);
        assert_eq!(
            line(|it| { it.archived = true; it.updated_at = 1_798_240_663; }),
            ["T", "보관됨: 누르면 읽기용으로 엽니다", &format!("마지막 대화: {exact}")]
        );
    }
    assert_eq!(line(|it| it.deleted = true), ["T", "Deleted: the record of the conversation is gone"]);
    assert_eq!(line(|it| (it.provider, it.provider_session) = ("browser".into(), "https://a.test/page".into())), ["T", "https://a.test/page"], "a remembered page says its address");
    let marks = |change: fn(&mut ChatEntry)| { let mut it = chat("p9", "T"); change(&mut it); a.talk_lines(&it).into_iter().map(|l| l.0).collect::<Vec<_>>() };
    assert_eq!(marks(|it| { it.archived = true; it.updated_at = 1_798_240_663; }), [Mark::Name, Mark::Meta, Mark::Meta]);
    assert_eq!(marks(|it| it.deleted = true), [Mark::Name, Mark::Meta]);
    assert_eq!(marks(|it| (it.provider, it.provider_session) = ("browser".into(), "https://a.test/page".into())), [Mark::Name, Mark::Meta]);
}
