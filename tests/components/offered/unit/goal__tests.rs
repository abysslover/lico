use super::*;

#[test]
fn a_goal_is_what_the_program_says_and_a_reached_one_is_none() {
    let said = |status: &str| Goal::of(&json!({"objective": "a better\u{7} picture", "status": status}));
    for (status, state) in [("active", "active"), ("paused", "paused"), ("blocked", "blocked"), ("usageLimited", "usage"), ("budgetLimited", "budget"), ("newWord", "paused")] {
        let goal = said(status).unwrap();
        assert_eq!((goal.state, goal.objective.as_str(), goal.active()), (state, "a better picture", state == "active"));
        assert_eq!(goal.entry(), json!({"state": state, "objective": "a better picture"}));
        assert_eq!(Goal::of_entry(&goal.handed()), Some(goal.clone()));
        assert_eq!(Goal::of_entry(&goal.entry()).map(|g| g.objective), Some(goal.objective.clone()), "an earlier build says no more");
        assert_eq!(goal.told().contains("/goal resume"), state != "active", "{}", goal.told());
    }
    assert!(said("usageLimited").unwrap().told().contains("usage limit"));
    assert_eq!((said("complete"), Goal::of(&Value::Null)), (None, None));
}

#[test]
fn a_goal_is_carried_whole_and_stands_as_it_stood() {
    let long = format!("first line\nsecond {}", "x".repeat(500));
    for status in ["active", "paused", "blocked", "usageLimited", "budgetLimited"] {
        let goal = Goal::of(&json!({"objective": long, "status": status})).unwrap();
        assert!(goal.objective.chars().count() <= MAX_OBJECTIVE && !goal.objective.contains('\n'));
        assert_eq!(goal.carried(), json!({"objective": long, "status": status}));
        assert_eq!(Goal::of_entry(&goal.handed()).unwrap().carried(), goal.carried());
    }
}

#[test]
fn only_the_two_commands_are_taken_and_each_word_is_what_the_terminal_means_by_it() {
    for (line, word) in [
        ("/goal", GoalWord::Show),
        ("/goal resume", GoalWord::Resume),
        (" /goal  Resume ", GoalWord::Resume),
        ("/goal continue", GoalWord::Resume),
        ("/goal pause", GoalWord::Pause),
        ("/goal clear", GoalWord::Clear),
        ("/goal edit a sharper picture", GoalWord::Edit("a sharper picture".into())),
        ("/goal resume the drawing", GoalWord::Set("resume the drawing".into())),
        ("/goal 계속 진행해서\n목표 개선", GoalWord::Set("계속 진행해서\n목표 개선".into())),
        ("/persistent", GoalWord::Persist(true)),
        ("/persistence", GoalWord::Persist(true)),
        ("/persistent off", GoalWord::Persist(false)),
    ] {
        assert_eq!(goal_word(line), Some(word), "{line}");
    }
    for line in ["goal", "/goals", "/persistent please", "tell me of /goal", "/compact", ""] {
        assert_eq!(goal_word(line), None, "{line}");
    }
}

#[test]
fn the_commands_come_before_the_skills_and_the_mode_only_where_a_model_has_it() {
    let model = |id: &str, efforts: &[&str]| Model { id: id.into(), name: id.into(), efforts: efforts.iter().map(|e| e.to_string()).collect() };
    let skill = || vec![Command { insert: "$draw".into(), ..Command::default() }];
    let names = |models: &[Model]| commands_of_codex(models, skill()).into_iter().map(|c| c.insert).collect::<Vec<_>>();
    assert_eq!(names(&[model("a", &["low"])]), ["/goal", "/compact", "$draw"]);
    let both = [model("a", &["low"]), model("b", &["low", "persistent"])];
    assert_eq!(names(&both), ["/goal", "/persistent", "/compact", "$draw"]);
    assert_eq!(persistent_models(&both), ["b"]);
    let again = commands_of_codex(&both, commands_of_codex(&both, skill()));
    assert_eq!(again.len(), 4, "said again with what was known, nothing comes twice");
    assert_eq!(commands_of_codex(&both, vec![skill()[0].clone(); 500]).len(), super::super::MAX_COMMANDS);
}
