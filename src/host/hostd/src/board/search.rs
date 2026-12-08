//! The word search of a board (`board.search`): "was this already decided or done?" by words, over the cards, the answers, the notes and the events. A word matches by its beginning, so a Korean word
//! is found with the endings that join to it ("결정" finds "결정을" and "결정이"). The caller's words are cut into plain words and quoted; nothing of them is ever taken as the query language of the engine.

use super::store::Board;
use super::Error;

pub const MAX_WORDS: usize = 8;
pub const MAX_LIMIT: i64 = 100;

#[derive(Debug, PartialEq)]
pub struct Hit {
    /// `card`, `note`, `answer` or `event`.
    pub kind: &'static str,
    /// The card id as text, or the key of a note.
    pub reference: String,
    pub snippet: String,
    pub rank: f64,
}

/// `"word"* "word"*`: every word, each by its beginning. `None` when the text has no word.
pub fn query_of(text: &str) -> Option<String> {
    let words: Vec<String> = text.split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty()).take(MAX_WORDS).map(|w| format!("\"{w}\"*")).collect();
    if words.is_empty() {
        None
    } else {
        Some(words.join(" "))
    }
}

impl Board {
    /// The best hits of all four kinds, best first, at most `limit` (1..=100).
    pub fn search(&self, words: &str, limit: i64) -> Result<Vec<Hit>, Error> {
        let query = query_of(words).ok_or(Error::Refused("empty_query"))?;
        let limit = limit.clamp(1, MAX_LIMIT);
        let mut hits = Vec::new();
        let queries: [(&'static str, &str); 3] = [
            ("card", "SELECT rowid, snippet(card_fts, -1, '[', ']', '...', 12), rank FROM card_fts WHERE card_fts MATCH ?1 ORDER BY rank LIMIT ?2"),
            ("note", "SELECT (SELECT key FROM notes WHERE rowid = note_fts.rowid), snippet(note_fts, 1, '[', ']', '...', 12), rank FROM note_fts WHERE note_fts MATCH ?1 ORDER BY rank LIMIT ?2"),
            ("said", "SELECT kind || ':' || ref, snippet(said_fts, 2, '[', ']', '...', 12), rank FROM said_fts WHERE said_fts MATCH ?1 ORDER BY rank LIMIT ?2"),
        ];
        for (kind, sql) in queries {
            let mut stmt = self.conn.prepare(sql)?;
            let rows = stmt.query_map(rusqlite::params![query, limit], |r| Ok((r.get::<_, rusqlite::types::Value>(0)?, r.get::<_, String>(1)?, r.get::<_, f64>(2)?)))?;
            for row in rows {
                let (reference, snippet, rank) = row?;
                let reference = match reference {
                    rusqlite::types::Value::Integer(i) => i.to_string(),
                    rusqlite::types::Value::Text(t) => t,
                    _ => String::new(),
                };
                let (kind, reference) = if kind == "said" {
                    match reference.split_once(':') {
                        Some(("answer", card)) => ("answer", card.to_string()),
                        Some((_, card)) => ("event", card.to_string()),
                        None => ("event", reference),
                    }
                } else {
                    (kind, reference)
                };
                hits.push(Hit { kind, reference, snippet, rank });
            }
        }
        hits.sort_by(|a, b| a.rank.partial_cmp(&b.rank).unwrap_or(std::cmp::Ordering::Equal));
        hits.truncate(limit as usize);
        Ok(hits)
    }
}
