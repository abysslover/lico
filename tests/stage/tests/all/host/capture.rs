//! `lico capture`, and `lico xjob capture`, the hidden side of it that a host starts: a small display of its own and no host. The rules for the points have their own tests beside the code; here the
//! command line is: the answer line, the ends, every reason of a failure, and the files left behind. The screen is read by the test too, and the two agree in every point.

use crate::cli::{alone, ended};
use lico_png::testing::read_png;
use lico_stage::{repo, Display, Folder, Shot};
use serde_json::{json, Value};
use std::os::unix::fs::PermissionsExt;
use std::path::Path;
use std::process::Command;

/// Wider than 1568, so that the copy for the agent is a shrunk one.
const WIDE: (u16, u16) = (1700, 120);

/// Runs the command, and returns how it ended and the one line it answered.
#[track_caller]
fn answer(display: Option<&str>, at: &Path, args: &[&str]) -> (i32, Value) {
    let mut command = alone(args);
    command.envs(display.map(|name| ("DISPLAY", name))).current_dir(at);
    let (end, printed, said) = ended(&mut command);
    assert!(printed.lines().count() == 1 && printed.ends_with('\n'), "{args:?}: {printed}{said}");
    (end, serde_json::from_str(&printed).unwrap())
}

fn painted(size: (u16, u16)) -> Display {
    let display = Display::sized(size.0, size.1);
    display.paint();
    display
}

/// The bytes of a part of what a display shows.
fn part(shot: &Shot, left: usize, top: usize, width: usize, height: usize) -> Vec<u8> {
    let points = (top..top + height).flat_map(|y| (left..left + width).map(move |x| (x, y)));
    points.flat_map(|(x, y)| shot.at(x, y).to_be_bytes()[1..].to_vec()).collect()
}

/// The size and the points of a picture, read by a reader that shares nothing with the writer.
#[track_caller]
fn picture(path: &Path) -> (u32, u32, Vec<u8>) {
    let read = read_png(&std::fs::read(path).unwrap()).unwrap();
    (read.w, read.h, read.pix)
}

fn names(at: &Path) -> Vec<String> {
    let mut names: Vec<String> = std::fs::read_dir(at).unwrap().map(|entry| entry.unwrap().file_name().into_string().unwrap()).collect();
    names.sort();
    names
}

fn text(path: &Path) -> &str {
    path.to_str().unwrap()
}

#[test]
fn a_capture_answers_with_one_line_and_its_file_shows_the_screen_point_for_point() {
    let (display, folder) = (painted(WIDE), Folder::new());
    let (whole, small) = (folder.join("shot.png"), folder.join("shot.agent.png"));
    let (end, said) = answer(Some(&display.name), folder.path(), &["capture", "--out", text(&whole)]);
    assert!(end == 0 && said["ok"] == 1, "{said}");
    assert_eq!((&said["path"], &said["width"], &said["height"], &said["offset"]), (&json!(whole), &json!(1700), &json!(120), &json!({"x": 0, "y": 0})));
    let size = |path: &Path| std::fs::metadata(path).unwrap().len();
    assert_eq!(said["bytes"], size(&whole));
    assert!(said["server"]["vendor"].as_str().is_some_and(|name| !name.is_empty()) && said["server"]["release"].is_i64(), "{said}");
    let agent = &said["agent"];
    assert_eq!((&agent["path"], &agent["width"], &agent["height"], &agent["bytes"]), (&json!(small), &json!(1568), &json!(111), &json!(size(&small))));
    assert!((agent["scale"].as_f64().unwrap() - 1568.0 / 1700.0).abs() < 1e-12, "{agent}");
    for path in [&whole, &small] {
        assert_eq!(std::fs::metadata(path).unwrap().permissions().mode() & 0o7777, 0o600, "{path:?}");
    }
    assert_eq!(picture(&whole), (1700, 120, part(&display.shot(), 0, 0, 1700, 120)));
    let (width, height, _) = picture(&small);
    assert_eq!((width, height), (1568, 111));
    assert_eq!(names(folder.path()), ["shot.agent.png", "shot.png"]);
}

#[test]
fn a_part_of_the_screen_and_a_window_say_where_they_were_and_a_small_one_needs_no_copy() {
    let (display, folder) = (painted(WIDE), Folder::new());
    let out = folder.join("r.png");
    let (end, said) = answer(Some(&display.name), folder.path(), &["capture", "--region", "30,20,101,33", "--out", text(&out)]);
    assert!(end == 0 && said["width"] == 101 && said["height"] == 33 && said["offset"] == json!({"x": 30, "y": 20}), "{said}");
    assert_eq!(said["agent"], json!({"path": out, "width": 101, "height": 33, "bytes": said["bytes"], "scale": 1.0}));
    assert_eq!(names(folder.path()), ["r.png"]);
    assert_eq!(picture(&out), (101, 33, part(&display.shot(), 30, 20, 101, 33)));
    // the ground is a window too, and its number is the same in both ways of writing it
    let ground = display.windows(|_| true)[0];
    for form in [ground.to_string(), format!("{ground:#x}")] {
        let (end, said) = answer(Some(&display.name), folder.path(), &["capture", "--window", &form, "--out", text(&folder.join("w.png"))]);
        assert!(end == 0 && said["width"] == 1700 && said["height"] == 120 && said["offset"] == json!({"x": 0, "y": 0}), "{said}");
    }
}

#[test]
fn every_failure_has_one_reason_and_leaves_no_file() {
    let (display, folder) = (painted(WIDE), Folder::new());
    let cases: [(&str, &str, i32); 12] = [
        ("", "usage", 1),
        ("--screen", "usage", 1),
        ("--out", "usage", 1),
        ("--screen --region 0,0,1,1 --out x.png", "usage", 1),
        ("--window 12x --out x.png", "usage", 1),
        ("--bogus --out x.png", "usage", 1),
        ("--region 1,2,3 --out x.png", "bad_region", 2),
        ("--region 0,0,0,5 --out x.png", "bad_region", 2),
        ("--region 1,0,1700,5 --out x.png", "bad_region", 2),
        ("--region 0,119,5,2 --out x.png", "bad_region", 2),
        ("--window 0x7ffffff0 --out x.png", "no_such_window", 2),
        ("--out /CANARY-no-such-folder/x.png", "write_failed", 2),
    ];
    for (words, reason, code) in cases {
        let args: Vec<&str> = ["capture"].into_iter().chain(words.split_whitespace()).collect();
        let (end, said) = answer(Some(&display.name), folder.path(), &args);
        assert_eq!((end, &said["ok"], &said["error"]), (code, &json!(0), &json!(reason)), "{words}: {said}");
        assert_eq!(names(folder.path()), [""; 0], "{words}");
    }
    // the copy for the agent cannot have its place: neither picture is left, whole or half
    std::fs::create_dir(folder.join("x.agent.png")).unwrap();
    let (end, said) = answer(Some(&display.name), folder.path(), &["capture", "--out", "x.png"]);
    assert_eq!((end, &said["error"]), (2, &json!("write_failed")), "{said}");
    assert_eq!(names(folder.path()), ["x.agent.png"]);
}

#[test]
fn a_display_that_is_not_there_and_one_with_other_colours_are_said() {
    let folder = Folder::new();
    // `:4999` is nobody's
    for display in [Some(":4999"), None] {
        for job in [&["capture"][..], &["xjob", "capture"]] {
            let (end, said) = answer(display, folder.path(), &[job, &["--out", "/CANARY-x/x.png"]].concat());
            assert_eq!((end, &said["error"]), (2, &json!("no_display")), "{display:?} {job:?}");
        }
    }
    let poor = Display::with_depth(320, 200, 16);
    let (end, said) = answer(Some(&poor.name), folder.path(), &["capture", "--out", "x.png"]);
    assert_eq!((end, &said["error"]), (2, &json!("unsupported_screen")), "{said}");
    assert_eq!(names(folder.path()), [""; 0]);
}

#[test]
fn the_job_a_host_starts_is_the_same_command_under_a_hidden_name() {
    let (display, folder) = (painted((400, 240)), Folder::new());
    let (a, b) = (folder.join("a.png"), folder.join("b.png"));
    // odd sizes; it is not shrunk
    let region = ["--region", "13,9,321,199", "--out"];
    let by_job = answer(Some(&display.name), folder.path(), &[&["xjob", "capture"], &region[..], &[text(&a)]].concat());
    let by_command = answer(Some(&display.name), folder.path(), &[&["capture"], &region[..], &[text(&b)]].concat());
    assert_eq!((by_job.0, by_command.0), (0, 0));
    let mut expected = by_command.1;
    let bytes = std::fs::read(&a).unwrap();
    let known = ["ok", "path", "width", "height", "bytes", "offset", "server", "agent"].into_iter().collect::<std::collections::BTreeSet<_>>();
    assert_eq!(expected.as_object().unwrap().keys().map(String::as_str).collect::<std::collections::BTreeSet<_>>(), known);
    assert_eq!((&expected["ok"], &expected["width"], &expected["height"], &expected["offset"], &expected["bytes"]), (&json!(1), &json!(321), &json!(199), &json!({"x": 13, "y": 9}), &json!(bytes.len())));
    (expected["path"], expected["agent"]["path"]) = (json!(a), json!(a));
    assert_eq!(by_job.1, expected);
    assert_eq!(expected["agent"]["scale"], 1.0);
    assert_eq!(picture(&a), (321, 199, part(&display.shot(), 13, 9, 321, 199)));
    assert!(bytes == std::fs::read(&b).unwrap() && names(folder.path()) == ["a.png", "b.png"]);
}

#[test]
fn a_job_that_cannot_be_done_answers_one_line_with_the_end_of_the_command() {
    let (display, folder) = (painted((400, 240)), Folder::new());
    let cases: [(&str, &str, i32); 7] = [
        ("", "usage", 1),
        ("nosuchjob", "usage", 1),
        ("Capture --out x.png", "usage", 1),
        ("--screen --out x.png", "usage", 1),
        ("capture", "usage", 1),
        ("capture --region 1,2,3 --out x.png", "bad_region", 2),
        ("capture --bogus --out x.png", "usage", 1),
    ];
    for (words, reason, code) in cases {
        let args: Vec<&str> = ["xjob"].into_iter().chain(words.split_whitespace()).collect();
        // the name of a job is looked at before a display is
        let (end, said) = answer((words != "nosuchjob").then_some(display.name.as_str()), folder.path(), &args);
        assert_eq!((end, &said["ok"], &said["error"]), (code, &json!(0), &json!(reason)), "{words}: {said}");
        let detail = said["detail"].as_str().unwrap();
        assert!(!detail.is_empty() && (words != "nosuchjob" || detail.contains(words)), "{words}: {detail}");
        assert_eq!(names(folder.path()), [""; 0], "{words}");
    }
}

#[test]
fn no_usage_text_and_no_readme_names_the_hidden_job() {
    let folder = Folder::new();
    let mut usage = false;
    for args in [&[][..], &["--help"], &["help"], &["capture"], &["bogus"]] {
        let (_, printed, said) = ended(alone(args).current_dir(folder.path()));
        assert!(!format!("{printed}{said}").contains("xjob"), "{args:?}");
        usage |= args.is_empty() && format!("{printed}{said}").contains("usage: lico");
    }
    assert!(usage, "the usage text was looked at");
    let listed = Command::new("git").args(["ls-files", "-z", "--", "*README*"]).current_dir(repo()).output().unwrap();
    let listed = String::from_utf8(listed.stdout).unwrap();
    let readmes: Vec<&str> = listed.split_terminator('\0').collect();
    assert!(readmes.contains(&"README.md"), "{readmes:?}");
    for name in readmes {
        let data = std::fs::read(repo().join(name)).unwrap_or_else(|cause| panic!("{name}: {cause}"));
        assert!(!String::from_utf8_lossy(&data).contains("xjob"), "{name}");
    }
}
