//! Does a component hold what it promises by its own tests? A source file of a component is SOLID when every small change of it (`solid_changes.rs`; one at a time, in a
//! copy of the tree) makes a test of the component fail: then the component's own tests answer for a change inside that file, and the tests of the modules that use the
//! component are left out. The proof is a record in `tests/solid.toml`: the hash of the file and of the test code of its component at the moment every change was
//! noticed. A file that changed since has to earn its record again; until it does it is asked about as before. What more must be so for a change to keep its users out:
//! `solid_records::solid_change`. "Solid" means solid against these changes, no more.
//!
//!   cargo xtask solid measure PATH... [--workers K]   run the changes of each file; record those that hold, say what was not noticed (nothing is recorded with --dry)
//!                             [--times]               also the seconds of each part of the measure and of its ten longest changes
//!                             [--whole]               run every change: take nothing from the last measure (`solid_kept.rs`)
//!   cargo xtask solid survey COMPONENT_DIR...         the same for every source of the components, as a table
//!   cargo xtask solid verify [--since REV]            run the records again (all, or those whose line changed since REV), every change of each: each must still hold
//!   cargo xtask solid again                           measure again the records that are not of the tree as it is (a changed file, changed tests)
//!   cargo xtask solid list                            the records, and whether each is of the file and the tests as they are
//!   cargo xtask solid changes PATH...                 what a measure of each file would try, one change a line; nothing is run

use crate::solid_changes::{changes, names, Change, NOT_CHANGED, SWAPS};
use crate::solid_kept::{self, short, End, Ended, Made};
use crate::solid_mirror::{digests, listed, mirror, Reader};
use crate::solid_records::{component_of, record, records, shown, sources, stale, test_lines, write_records, Got, Results, RECORDS};
use crate::solid_run::{cargo_test, empty, own_env, reported, test_seconds, Caged, Ran, Run, MEMORY};
use crate::solid_surface::{digest_lines, parts, read_text_lossy, SolidIndex};
use crate::{sha256, toml};
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::Instant;

/// Tests that run longer than the larger of these did not end: seconds, and times what they take unchanged.
pub const PATIENCE: (f64, f64) = (60.0, 20.0);
/// The seconds the tests may take as the tree is, with the build.
const UNCHANGED: f64 = 1800.0;

pub type Runner<'a> = &'a (dyn Fn(&Run) -> Result<Ran, String> + Sync);

/// How a measure is made.
pub struct Measure<'a> {
    pub root: &'a Path,
    /// Where the copies of the tree, their builds and what was found lie.
    pub work: &'a Path,
    pub workers: usize,
    /// A change is not run when the last measure says how it ends and still says it of the tree as it is.
    pub reuse: bool,
    pub patience: (f64, f64),
    pub run: Runner<'a>,
}

/// The seconds of each part of a measure, and of each change that was run.
#[derive(Debug, Default)]
pub struct Times {
    pub copies: f64,
    pub unchanged: f64,
    pub changes: f64,
    pub kept: u64,
    pub each: Vec<Took>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Took {
    pub seconds: f64,
    pub path: String,
    pub line: usize,
    pub kind: &'static str,
    pub end: End,
}

struct Job<'a> {
    source: &'a Source,
    change: Change,
    name: String,
}

struct Source {
    path: String,
    component: String,
    text: String,
    promise: String,
}

/// Runs `work` once for each number under `workers`, at the same time; the first error of any.
fn together(workers: usize, work: impl Fn(usize) -> Result<(), String> + Sync) -> Result<(), String> {
    std::thread::scope(|scope| {
        let running: Vec<_> = (0..workers).map(|i| { let work = &work; scope.spawn(move || work(i)) }).collect();
        running.into_iter().map(|one| one.join().unwrap_or_else(|_| Err("a worker of the measure died".to_string()))).fold(Ok(()), Result::and)
    })
}

/// The part of the tests inside the library is built and run first, and all of them only when that part noticed nothing: a changed source that the first ones notice costs
/// one build, not three.
fn first_the_library(run: Runner, whole: Run) -> Result<Ran, String> {
    let part = run(&Run { only: &["--lib"], ..whole })?;
    if matches!(part.end, End::Noticed | End::NoEnd | End::NoBuild) { Ok(part) } else { run(&whole) }
}

/// Runs the changes of each source file against the tests of its component. An error when the tests of a component fail before any change is made. What the runs left in
/// their scratch folders is taken away at the end, however it ends.
pub fn measure(paths: &[String], how: &Measure) -> Result<(Results, Times), String> {
    std::fs::create_dir_all(how.work).map_err(|e| format!("{}: {e}", how.work.display()))?;
    let work = how.work.canonicalize().map_err(|e| format!("{}: {e}", how.work.display()))?; // the short name: a socket of a test lives under it
    let found = measured(paths, how, &work);
    let mut left = Ok(());
    for i in 0.. {
        // the places of an earlier measure with more workers too
        let place = work.join(format!("place{i}"));
        if !place.exists() {
            break;
        }
        left = left.and(empty(&place.join("scratch")));
    }
    let found = found?;
    left.map(|_| found)
}

fn measured(paths: &[String], how: &Measure, work: &Path) -> Result<(Results, Times), String> {
    let (began, files) = (Instant::now(), listed(how.root)?);
    let tool = sha256::hex(format!("{:?}", (solid_kept::FORMAT, SWAPS, NOT_CHANGED, how.patience)).as_bytes());
    let mut sources = Vec::new();
    for path in paths.iter().collect::<BTreeSet<_>>() {
        let text = std::fs::read(how.root.join(path)).map_err(|e| format!("{path}: {e}"))?;
        let text = String::from_utf8(text).map_err(|e| format!("{path}: {e}"))?;
        let component = component_of(path).ok_or_else(|| format!("{path} is no source of a component"))?.to_string();
        sources.push(Source { path: path.clone(), component, promise: digest_lines(&parts(&text).map_err(|e| format!("{path}: {e}"))?.promise), text });
    }
    let (mut jobs, mut packages, mut tests_of) = (Vec::new(), BTreeMap::new(), BTreeMap::new());
    let (mut results, mut known) = (Results::new(), BTreeMap::<String, BTreeMap<String, Ended>>::new());
    for source in &sources {
        if !packages.contains_key(&source.component) {
            let manifest = how.root.join("components").join(&source.component).join("Cargo.toml");
            let about = toml::parse(&std::fs::read_to_string(&manifest).map_err(|e| format!("{}: {e}", manifest.display()))?)?;
            packages.insert(source.component.clone(), about["package"]["name"].as_str().ok_or_else(|| format!("{}: no name", manifest.display()))?.to_string());
            tests_of.insert(source.component.clone(), short(&test_lines(&source.component, &files, how.root)));
        }
        let made = Made { promise: &source.promise, tests: &tests_of[&source.component], tool: &tool };
        let before = if how.reuse { solid_kept::read(work, &source.path, made) } else { BTreeMap::new() };
        let (got, ended) = (results.entry(source.path.clone()).or_default(), known.entry(source.path.clone()).or_default());
        let found = changes(&source.text)?;
        for (name, change) in names(&source.text, &found)?.into_iter().zip(found) {
            if let Some((end, left)) = before.get(&name) {
                got.count(&source.text, change.line, change.kind, *end, left, "");
                got.kept += 1;
                ended.insert(name, (*end, left.clone()));
            } else {
                jobs.push(Job { source, change, name });
            }
        }
    }
    let workers = how.workers.min(jobs.len()).max(1);
    let (trees, places) = ((0..workers).map(|i| work.join(format!("tree{i}"))).collect::<Vec<_>>(), (0..workers).map(|i| work.join(format!("place{i}"))).collect::<Vec<_>>());
    let (of_files, reader) = (digests(how.root, &files), Reader::new(how.root));
    together(workers, |i| mirror(&trees[i], &files, &of_files, &reader))?;
    drop(reader);
    let mut times = Times { copies: began.elapsed().as_secs_f64(), ..Times::default() };

    // The tests as they are must pass, in every copy: that also builds each copy once.
    let (began, mut limits, mut ended) = (Instant::now(), BTreeMap::new(), BTreeMap::new());
    for (component, package) in &packages {
        let firsts = Mutex::new(BTreeMap::new());
        together(workers, |i| {
            let ran = (how.run)(&Run { tree: &trees[i], place: &places[i], package, limit: UNCHANGED, only: &[] })?;
            firsts.lock().map_err(|e| e.to_string())?.insert(i, ran);
            Ok(())
        })?;
        let firsts = firsts.into_inner().map_err(|e| e.to_string())?;
        if let Some(bad) = firsts.values().find(|ran| ran.end != End::Survived) {
            let why = if bad.end == End::NoEnd { "the tests did not end" } else { &bad.said };
            return Err(format!("{package}: its own tests do not pass as the tree is, so nothing can be said: {why}"));
        }
        if jobs.iter().any(|job| job.source.component == *component) {
            // the time of the tests alone, without that of the build
            limits.insert(component.clone(), how.patience.0.max(how.patience.1 * test_seconds(&firsts[&0].said, firsts[&0].seconds)));
            ended.insert(component.clone(), reported(&firsts[&0].said));
        }
    }
    times.unchanged = began.elapsed().as_secs_f64();

    let began = Instant::now();
    jobs.reverse();
    let (queue, found) = (Mutex::new(jobs), Mutex::new((&mut results, &mut known, &mut times.each)));
    together(workers, |i| loop {
        let Some(job) = queue.lock().map_err(|e| e.to_string())?.pop() else { return Ok(()) };
        let (source, change, copy) = (job.source, &job.change, trees[i].join(&job.source.path));
        let put = |text: &str| std::fs::write(&copy, text).map_err(|e| format!("{}: {e}", copy.display()));
        put(&change.made_in(&source.text))?;
        let ran = first_the_library(how.run, Run { tree: &trees[i], place: &places[i], package: &packages[&source.component], limit: limits[&source.component], only: &[] });
        put(&source.text)?;
        let ran = ran?;
        let mut left = Vec::new();
        if ran.end == End::NoEnd {
            let (all, said) = (&ended[&source.component], reported(&ran.said));
            left = said.iter().flat_map(|(program, tests)| all.get(program).into_iter().flat_map(move |all| all.difference(tests).cloned())).collect();
            left.sort();
            left.truncate(4);
        }
        let mut found = found.lock().map_err(|e| e.to_string())?;
        found.2.push(Took { seconds: ran.seconds, path: source.path.clone(), line: change.line, kind: change.kind, end: ran.end });
        found.0.entry(source.path.clone()).or_default().count(&source.text, change.line, change.kind, ran.end, &left, &ran.said);
        found.1.entry(source.path.clone()).or_default().insert(job.name, (ran.end, left));
    })?;
    times.changes = began.elapsed().as_secs_f64();
    times.kept = results.values().map(|got| got.kept).sum();
    for source in &sources {
        solid_kept::write(work, &source.path, Made { promise: &source.promise, tests: &tests_of[&source.component], tool: &tool }, &known[&source.path])?;
    }
    for got in results.values_mut() {
        got.missed.sort();
        got.waited.sort();
    }
    Ok((results, times))
}

/// What is said of a measure, a line each.
pub fn report(results: &Results) -> Vec<String> {
    let mut said = Vec::new();
    let some = |n: u64, words: &str| if n > 0 { format!(" ({n} {words})") } else { String::new() };
    for (path, got) in results {
        let state = if got.holds() { "SOLID" } else if got.built == 0 { "no change to try" } else { "not solid" };
        let more = some(got.no_end, "by tests that did not end") + &some(got.no_build, "did not build") + &some(got.kept, "as the last measure found them");
        said.push(format!("{state:17} {:4} of {:4} changes noticed{more}  {path}", got.noticed, got.built));
        said.extend(got.missed.iter().map(|(no, kind, text)| format!("    not noticed: line {no} ({kind}): {text}")));
        said.extend(got.waited.iter().map(|(no, kind, text)| format!("    noticed only by tests that did not end: line {no} ({kind}): {text}")));
    }
    let sum = |of: fn(&Got) -> u64| results.values().map(of).sum::<u64>();
    let (built, kept) = (sum(|g| g.built), sum(|g| g.kept));
    let taken = if kept > 0 { format!("; {} run now, {kept} taken as the last measure found them", built + sum(|g| g.no_build) - kept) } else { String::new() };
    said.push(format!("{} of {} file(s) solid; {} of {built} changes noticed{taken}", sum(|g| u64::from(g.holds())), results.len(), sum(|g| g.noticed)));
    said
}

/// What is said of the time of a measure, a line each.
pub fn report_times(times: &Times, workers: usize) -> Vec<String> {
    let run = times.each.len();
    let mut took: Vec<f64> = times.each.iter().map(|one| one.seconds).collect();
    took.sort_by(f64::total_cmp);
    if took.is_empty() {
        took.push(0.0);
    }
    let mut said = vec![
        format!("seconds: {:.1} the copies, {:.1} the tests as they are, {:.1} the changes ({run} run on {} worker(s), {} not run)", times.copies, times.unchanged, times.changes, workers.min(run.max(1)), times.kept),
        format!("  a change: least {:.1} s, middle {:.1} s, most {:.1} s; all of them one after another {:.1} s", took[0], took[took.len() / 2], took[took.len() - 1], took.iter().sum::<f64>()),
    ];
    let mut longest: Vec<&Took> = times.each.iter().collect();
    longest.sort_by(|a, b| b.seconds.total_cmp(&a.seconds));
    said.extend(longest.iter().take(10).map(|one| format!("  {:6.1} s  {:8}  {}:{} ({})", one.seconds, one.end.word(), one.path, one.line, one.kind)));
    said
}

/// Where the copies and the builds of a measure lie: under the build root when one is named, in the target folder of cargo when that is, else under `private/build`.
pub fn work_folder(root: &Path, named: impl Fn(&str) -> Option<String>) -> PathBuf {
    let named = |name| named(name).filter(|folder| !folder.is_empty()).map(PathBuf::from);
    named("LICO_BUILD_ROOT").or_else(|| named("CARGO_TARGET_DIR")).unwrap_or_else(|| root.join("private").join("build")).join("solid")
}

#[derive(Debug, Default)]
struct Asked {
    mode: String,
    rest: Vec<String>,
    workers: usize,
    since: Option<String>,
    dry: bool,
    times: bool,
    whole: bool,
}

fn asked(args: &[String]) -> Option<Asked> {
    let (mut found, mut words, mut args) = (Asked { workers: 4, ..Asked::default() }, Vec::new(), args.iter());
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--workers" => found.workers = args.next()?.parse().ok()?,
            "--since" => found.since = Some(args.next()?.clone()),
            "--root" => drop(args.next()?),
            "--dry" => found.dry = true,
            "--times" => found.times = true,
            "--whole" => found.whole = true,
            word if word.starts_with('-') => return None,
            word => words.push(word.to_string()),
        }
    }
    found.mode = if words.is_empty() { "list".to_string() } else { words.remove(0) };
    found.rest = words;
    Some(found)
}

const USAGE: &str = "usage: cargo xtask solid measure PATH... | survey COMPONENT_DIR... | verify [--since REV] | again | list | changes PATH...   [--workers K] [--times] [--whole] [--dry]";

/// `cargo xtask solid ...`: how the program ends.
pub fn main(root: &Path, args: &[String]) -> Result<u8, String> {
    let Some(mut asked) = asked(args) else {
        eprintln!("{USAGE}");
        return Ok(2);
    };
    let root = &root.canonicalize().map_err(|e| format!("{}: {e}", root.display()))?;
    let found = records(root);
    let run = |paths: &[String], reuse: bool| {
        let caged = Caged::new(root, &own_env(), MEMORY, Path::new("/proc/self/exe"))?; // this program, also when the file was built anew meanwhile
        let work = work_folder(root, |name| std::env::var(name).ok());
        measure(paths, &Measure { root, work: &work, workers: asked.workers, reuse, patience: PATIENCE, run: &|run| cargo_test(&caged, run) })
    };
    let say = |lines: Vec<String>| lines.iter().for_each(|line| println!("{line}"));
    match asked.mode.as_str() {
        "list" => {
            let old: BTreeMap<String, &str> = stale(root)?.into_iter().collect();
            for (path, r) in &found {
                let (state, why) = old.get(path).map_or(("as recorded", String::new()), |why| ("to measure again", format!("  ({why})")));
                println!("{state:17} {:4} changes  {path}{why}", r.changes);
            }
            println!("{} record(s), {} to measure again", found.len(), old.len());
            return Ok(0);
        }
        "changes" if !asked.rest.is_empty() => {
            for path in &asked.rest {
                let text = read_text_lossy(&root.join(path)).map_err(|e| format!("{path}: {e}"))?;
                let tried = changes(&text)?;
                for (change, name) in tried.iter().zip(names(&text, &tried)?) {
                    println!("{name} {path}:{}:{} {} {:?} {:?}", change.line, change.column, change.kind, change.old, change.new);
                }
            }
            return Ok(0);
        }
        "verify" => {
            let was = asked.since.as_ref().map(|rev| SolidIndex::parse(&shown(root, rev, RECORDS).unwrap_or_default()).records).unwrap_or_default();
            let mut paths: Vec<String> = found.iter().filter(|(path, r)| was.get(*path) != Some(r)).map(|(path, _)| path.clone()).collect();
            let old: Vec<String> = stale(root)?.into_iter().map(|(path, _)| path).filter(|path| paths.contains(path)).collect();
            paths.retain(|path| !old.contains(path));
            let results = if paths.is_empty() { Results::new() } else { run(&paths, false)?.0 };
            say(report(&results));
            let lost: Vec<String> = results.iter().filter(|(path, got)| !got.holds() || got.built != found[*path].changes).map(|(path, _)| path.clone()).collect();
            let named = |paths: &[String]| if paths.is_empty() { "none".to_string() } else { paths.join(", ") };
            println!("{} record(s) run again; not of the tree as it is: {}; no longer true: {}", paths.len(), named(&old), named(&lost));
            return Ok(u8::from(!lost.is_empty() || !old.is_empty()));
        }
        "again" => {
            let old = stale(root)?;
            let (there, gone): (Vec<_>, Vec<_>) = old.into_iter().map(|(path, _)| path).partition(|path| component_of(path).is_some() && root.join(path).is_file());
            if !gone.is_empty() {
                write_records(&found.into_iter().filter(|(path, _)| !gone.contains(path)).collect(), root)?;
            }
            if there.is_empty() {
                println!("every record is of the tree as it is ({} of files that are gone taken away)", gone.len());
                return Ok(0);
            }
            asked.rest = there;
        }
        "survey" => {
            let mut of_all = Vec::new();
            for component in &asked.rest {
                of_all.extend(sources(root, component.trim_end_matches('/').trim_start_matches("components/"))?);
            }
            asked.rest = of_all;
        }
        "measure" => {}
        _ => asked.rest.clear(),
    }
    if asked.rest.is_empty() || asked.rest.iter().any(|path| component_of(path).is_none()) {
        eprintln!("{USAGE}");
        return Ok(2);
    }
    let (results, times) = run(&asked.rest, !asked.whole)?;
    say(report(&results));
    if asked.times {
        say(report_times(&times, asked.workers));
    }
    if !asked.dry {
        record(&results, root)?;
    }
    Ok(u8::from(results.values().any(|got| !got.holds() && got.built > 0)))
}
