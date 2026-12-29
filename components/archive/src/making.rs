//! The new copies that are being made (`M33-P52`), and what the next pass does with those of a pass that was ended. The file `MAKING` beside the manifest names them, each name with a zero at its end, which no name
//! can have in it. When a store of agy and its log are both copied whole, it also says when the two are whole (`PAIR`), so that a pass that was ended after it put one of them in place is brought to its end.

use std::collections::HashSet;
use std::fs::{File, OpenOptions};
use std::io::Write;
use lico_os::unix::fs::OpenOptionsExt;
use std::path::{Path, PathBuf};

use super::copy::{self, Pace};
use super::manifest::{self, Entry, State};
use super::pass::{free_end, rename, set_aside_and_say, step, with_end, Config};

/// The file beside the manifest that names the new copies that are being made: a file is half of a copy because it is named here, never because of how it is called.
pub const MAKING: &str = ".making";
/// Where `MAKING` is written when the one that is there may not be lost.
const MAKING_NEW: &str = ".making.new";
/// How the words about a pair begin: after it the end of the names of its new copies, and in a line each what the manifest will say of them. (A name begins with that of a program.)
const PAIR: char = '=';

/// What is being made in this pass.
#[derive(Default)]
pub struct Making {
    dir: PathBuf,
    /// The names of what is half made and could not be removed. They are written down again with those of each new copy, until a pass has removed them.
    stuck: Vec<String>,
}

impl Making {
    /// Puts right what a pass left that was ended: the other one of a pair is put in place when one of it is, and what is half made and named is removed, and nothing else that only has such a name. The first
    /// pass that finds no `MAKING` removes the leftovers of the earlier versions, which did not say what they made. It is done once and not in each pass: a copy whose own name ends in `.part` may be there without
    /// a line, when the pass that put it there was ended.
    pub fn after_the_last_pass(cfg: &Config, state: &mut State, errors: &mut Vec<String>) -> Making {
        let mut making = Making { dir: cfg.dir.clone(), stuck: Vec::new() };
        match std::fs::read_to_string(cfg.dir.join(MAKING)) {
            Ok(said) => {
                // (what is without its end was cut while it was written, when nothing it tells of was done yet)
                let (pairs, names): (Vec<&str>, Vec<&str>) = said.split_inclusive('\0').filter_map(|word| word.strip_suffix('\0')).filter(|word| !word.is_empty()).partition(|word| word.starts_with(PAIR));
                for pair in pairs {
                    if let Err(e) = finish_the_pair(cfg, &pair[PAIR.len_utf8()..], state) {
                        errors.push(format!("a store or its log that an ended pass did not put in place: {e}"));
                    }
                }
                names.into_iter().for_each(|name| making.remove(name.to_string()));
            }
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                if let Ok(named) = manifest::parts(&cfg.dir) {
                    making.clean_parts(&cfg.dir, "", &named);
                }
                step();
                let _ = making.say(&[], &[]); // (what cannot be written is said when a copy is to be made)
                step();
            }
            Err(_) => {}
        }
        making
    }

    /// Writes down which new copies are made now, before any of them is there: their names below the archive. It is on the disk when this returns, so that it is never older than what is made. `places` are the names
    /// they will have: what is half made and has the name of one of them is a copy from then on, and is not to be removed any more.
    pub fn say(&mut self, names: &[String], places: &[String]) -> std::io::Result<()> {
        let safely = !self.stuck.is_empty();
        self.stuck.retain(|name| !places.contains(name));
        let text: String = self.stuck.iter().chain(names).flat_map(|name| [name, "\0"]).collect();
        // what is named there already is forgotten when it is written over and the pass ends then: it is only written over when nothing of it is needed
        let to = self.dir.join(if safely { MAKING_NEW } else { MAKING });
        let mut file = OpenOptions::new().create(true).write(true).truncate(true).mode(0o600).open(&to)?;
        file.write_all(text.as_bytes())?;
        file.sync_all()?;
        drop(file);
        if safely {
            rename(&to, &self.dir.join(MAKING))?;
            if let Ok(folder) = File::open(&self.dir) {
                let _ = folder.sync_all(); // (a folder cannot be opened so on Windows)
            }
        }
        Ok(())
    }

    /// Adds that the new copies of a pair, whose names have this end, are whole, and what the manifest will say of them. It is on the disk when this returns, and none of them is in place before.
    pub fn say_the_pair_is_whole<'a>(&self, end: &str, lines: impl Iterator<Item = &'a Entry>) -> std::io::Result<()> {
        let text: String = lines.map(|line| format!("\n{}", line.to_line())).collect();
        let mut file = OpenOptions::new().append(true).open(self.dir.join(MAKING))?;
        file.write_all(format!("{PAIR}{end}{text}\0").as_bytes())?;
        file.sync_all()
    }

    /// Removes what is half made, by its name below the archive. What cannot be removed now is not forgotten.
    pub fn remove(&mut self, name: String) {
        if remove_file(&self.dir.join(&name)).is_err_and(|e| e.kind() != std::io::ErrorKind::NotFound) && !self.stuck.contains(&name) {
            self.stuck.push(name);
        }
    }

    /// Asks once more for the removal of what could not be removed and has a name that a copy of this pass will have, so that it is not taken for that copy.
    pub fn try_again(&mut self, is_wanted: impl Fn(&str) -> bool) {
        let (wanted, rest): (Vec<String>, Vec<String>) = std::mem::take(&mut self.stuck).into_iter().partition(|name| is_wanted(name));
        self.stuck = rest;
        wanted.into_iter().for_each(|name| self.remove(name));
    }

    /// Removes the leftovers `*.part` of an earlier version below `dir`, which is `below` in the archive, but none of which a line of the manifest speaks (nothing else is touched, no link is followed).
    fn clean_parts(&mut self, dir: &Path, below: &str, named: &HashSet<String>) {
        let Ok(read) = std::fs::read_dir(dir) else { return };
        for entry in read.flatten() {
            let (Ok(kind), Ok(name)) = (entry.file_type(), entry.file_name().into_string()) else { continue };
            let path = if below.is_empty() { name } else { format!("{below}/{name}") };
            if kind.is_dir() {
                self.clean_parts(&entry.path(), &path, named);
            } else if kind.is_file() && path.ends_with(".part") && !named.contains(&path) {
                self.remove(path);
                step();
            }
        }
    }
}

fn remove_file(path: &Path) -> std::io::Result<()> {
    #[cfg(test)]
    super::tests::can_be_removed()?;
    std::fs::remove_file(path)
}

/// Puts the other one of a store and its log in place when a pass was ended between the two, and writes the lines of both. Nothing is done unless the bytes say that it was so: one is in its place and the other one
/// still beside it, each with the hash it was made with (an earlier version may have run since). What is in the place of the other one is set aside and not replaced: whether it was to be kept is not known here.
fn finish_the_pair(cfg: &Config, said: &str, state: &mut State) -> std::io::Result<()> {
    let mut words = said.split('\n');
    let making = words.next().unwrap_or_default();
    let Some(new) = words.map(Entry::from_line).collect::<Option<Vec<Entry>>>() else { return Ok(()) };
    let place = |e: &Entry| cfg.dir.join(&e.agent).join(&e.path);
    let (waiting, placed): (Vec<&Entry>, Vec<&Entry>) = new.iter().partition(|e| with_end(&place(e), making).is_file());
    if waiting.is_empty() || placed.is_empty() {
        return Ok(()); // both are in place, or neither
    }
    let mut pace = Pace::new(cfg.rate);
    for e in &new {
        let at = if waiting.contains(&e) { with_end(&place(e), making) } else { place(e) };
        if !at.is_file() || !copy::holds(&at, e.size, &e.sha256, &mut pace)? {
            return Ok(());
        }
    }
    let mut lines = Vec::new();
    for e in waiting {
        let at = place(e);
        if at.is_file() {
            let end = free_end(std::slice::from_ref(&at), &format!(".prev-{}", cfg.now));
            lines.extend(set_aside_and_say(cfg, &e.path, &end, state)?);
        }
        rename(&with_end(&at, making), &at)?;
        step();
        if let Some(folder) = at.parent().and_then(|folder| File::open(folder).ok()) {
            let _ = folder.sync_all();
        }
    }
    lines.extend(new.iter().map(|e| Entry { at: cfg.now, ..e.clone() })); // (the store is the last, as they were written down)
    manifest::append(&cfg.dir, &lines)?;
    lines.into_iter().for_each(|line| manifest::apply(state, line));
    Ok(())
}
