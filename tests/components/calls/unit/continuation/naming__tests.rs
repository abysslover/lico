use super::*;

fn known(all: &[(&str, &str)]) -> Vec<(String, String)> {
    all.iter().map(|(f, n)| (f.to_string(), n.to_string())).collect()
}

#[test]
fn the_name_is_the_project_of_the_folder_and_no_word_of_ours() {
    for (folder, name) in [
        ("/w/a/17_lico", "Lico"),
        ("/w/a/03_word_list", "WordList"),
        ("/w/a/SEG_ocular_segmentation", "SEG"),
        ("/w/a/TRI-UI_web_app", "TRI-UI"),
        ("/w/a/notes", "Notes"),
        ("/w/a/2026", "2026"),
        ("/w/a/A_b", "AB"),
    ] {
        assert_eq!(session_name(folder, &[], &[]).as_deref(), Some(name), "{folder}");
    }
    assert_eq!(session_name("/", &[], &[]), None);
    assert_eq!(session_name(&format!("/w/{}", "x".repeat(61)), &[], &[]), None, "a name the host would refuse is no name");
}

#[test]
fn what_the_person_writes_round_their_projects_is_learnt() {
    let all = known(&[
        ("/w/m/p1/01_avatar", "Pri-Avatar-Critique"),
        ("/w/m/p1/01_avatar", "Pri-Avatar-Helper"),
        ("/w/m/p1/02_director", "Pri-Director-Critique"),
        ("/x/y/z/SEG_eye", "SEG-Critique"),
        ("/x/y/z/web", "TRI-UI-Critique"),
    ]);
    assert_eq!(session_name("/w/m/p0/17_lico", &all, &[]).as_deref(), Some("Pri-Lico-Critique"), "another phase of the same group");
    assert_eq!(session_name("/x/y/z/CVE_vision", &all, &[]).as_deref(), Some("CVE-Critique"), "what stands in front belongs to the group");
    assert_eq!(session_name("/x/y/z/web", &all, &[]).as_deref(), Some("TRI-UI-Critique"), "the name the project goes by wins over its folder");
    let other = known(&[("/h/one", "One review"), ("/h/two", "Two review"), ("/h/two", "Two")]);
    assert_eq!(session_name("/h/three", &other, &[]).as_deref(), Some("Three review"), "any word, not one that is known here");
}

#[test]
fn a_name_given_once_is_no_habit() {
    let once = known(&[("/w/a/avatar", "Avatar-Critique"), ("/w/a/avatar", "old-Avatar"), ("/w/a/web", "Web-fix-the-login"), ("/w/a/list", "List-2"), ("/w/a/more", "More-2")]);
    assert_eq!(session_name("/w/a/lico", &once, &[]).as_deref(), Some("Lico"));
    let plain = known(&[("/w/a/avatar", "Avatar"), ("/w/a/web", "Web"), ("/w/a/list", "List"), ("/w/a/avatar", "Avatar-Test"), ("/w/a/web", "Web-Test")]);
    assert_eq!(session_name("/w/a/lico", &plain, &[]).as_deref(), Some("Lico"), "most of the projects go by their own name");
}

#[test]
fn a_name_that_an_open_session_has_gets_a_number() {
    let taken = ["Lico".to_string(), "Lico-2".to_string()];
    assert_eq!(session_name("/w/a/17_lico", &[], &taken[..1]).as_deref(), Some("Lico-2"));
    assert_eq!(session_name("/w/a/17_lico", &[], &taken).as_deref(), Some("Lico-3"));
}
