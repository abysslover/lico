//! The list that `agy` keeps of its own conversations, `conversation_summaries.db` beside the folder of them (`M33-P52`): the title, the folder and the conversation that started each. The store of a
//! conversation names none of the three. The program adds columns to the table with `ALTER TABLE`, so a column is found by its name in the text that made the table, and a row that was written before a column
//! was added has no value for it.

use std::collections::HashMap;
use std::path::Path;

use super::sqlite::{record, Db, Record, Refused, MAX_PAYLOAD};
use super::{columns, with_db_as};

/// What the list says of one conversation.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Summary {
    /// The title the program gave it, else the first line of its preview; empty when it has neither.
    pub title: String,
    /// The folder it works in, when the list names one of this computer.
    pub folder: Option<String>,
    /// The conversation that started it.
    pub parent: Option<String>,
    /// It is the conversation of a sub-agent.
    pub sub: bool,
}

/// Every conversation of the list in `folder` (the program's own folder), by its id. The program leaves this file readable for others, so it is not asked to be private as a conversation is.
pub fn summaries(folder: &Path) -> Result<HashMap<String, Summary>, Refused> {
    with_db_as(&folder.join("conversation_summaries.db"), false, &mut None, read)
}

fn read(db: &Db) -> Result<HashMap<String, Summary>, Refused> {
    let (root, sql) = db.table("conversation_summaries")?;
    let names = columns(&sql);
    let place = |name: &str| names.iter().position(|n| n == name);
    let (Some(id), Some(title)) = (place("conversation_id"), place("title")) else { return Err(Refused("columns")) };
    let (preview, uris, parent, depth, below) = (place("preview"), place("workspace_uris"), place("parent_conversation_id"), place("nesting_depth"), place("non_top_level"));
    let mut found = HashMap::new();
    db.rows_after(root, i64::MIN, &mut |row| {
        // of a row over the bound only the part in its page is read: the long column (`raw_summary`) is not asked for and stands after the texts, and a flag of 0 or 1 is told by the header of the row
        let whole = db.payload(&row, MAX_PAYLOAD)?;
        let Some(row) = record(whole.as_deref().unwrap_or(&row.local)) else { return Err(Refused("record")) };
        let Some(id) = words(&row, Some(id)) else { return Ok(true) };
        let parent = words(&row, parent).map(str::to_string);
        let above = |col: Option<usize>| col.and_then(|col| row.int(col)).is_some_and(|n| n > 0);
        let sub = parent.is_some() || above(below) || above(depth);
        let title = words(&row, Some(title)).or_else(|| words(&row, preview).and_then(|text| text.lines().next())).unwrap_or("").trim_end().to_string();
        found.insert(id.to_string(), Summary { title, folder: words(&row, uris).and_then(folder_of), parent, sub });
        Ok(true)
    })?;
    Ok(found)
}

/// The text of a column without the white space around it, when it has any.
fn words<'a>(row: &Record<'a>, col: Option<usize>) -> Option<&'a str> {
    row.text(col?).map(str::trim).filter(|text| !text.is_empty())
}

/// The first folder of this computer in a JSON list of addresses (`["file:///work/proj"]`).
fn folder_of(uris: &str) -> Option<String> {
    let uris: Vec<String> = serde_json::from_str(uris).ok()?;
    uris.iter().find_map(|uri| {
        let path = unescaped(uri.strip_prefix("file://")?)?;
        let path = if cfg!(windows) { path.trim_start_matches('/') } else { &path }; // file:///C:/work
        (lico_os::rooted(path) && !path.chars().any(char::is_control)).then(|| path.to_string())
    })
}

/// `text` with its `%XX` escapes undone; None when one is not two hex digits, or when what comes out is no text.
fn unescaped(text: &str) -> Option<String> {
    let (mut out, mut rest) = (Vec::with_capacity(text.len()), text.as_bytes());
    while let Some((first, after)) = rest.split_first() {
        rest = after;
        if *first != b'%' {
            out.push(*first);
            continue;
        }
        let hex = |at: usize| after.get(at).and_then(|b| (*b as char).to_digit(16));
        out.push((hex(0)? * 16 + hex(1)?) as u8);
        rest = &after[2..];
    }
    String::from_utf8(out).ok()
}
