//! The tabs of the Dashboard (M27-P04c): the host decides which tab a card stands in, so the window, `lico decision list` and any other reader get the same answer, and a page of a tab is read by a cursor on
//! `(updated_at, id)` (never an offset: a new card does not move the page being read, and the cost does not grow with the number of cards). The indexes of migration 4 serve the counts and the pages (measured with
//! 100,000 cards: the four counts 3.6 ms, a page 3 ms at the most). The rows are slim: the body and the options of a card come with `decision.get` when it is opened.

use super::cards::OTHER;
use super::store::Board;
use super::Error;
use rusqlite::params;

/// The tab of the Dashboard a card stands in. `All` is every card; the other three share the cards between them.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tab {
    /// The card is open: it waits for the person.
    Unanswered,
    /// Answered, and the asking session has not taken the answer yet (the telling is pending or waits for a session).
    Recorded,
    /// Answered and told (or seen, started, done), and the cards the asker withdrew.
    Decided,
    All,
    /// The answer that stands was automatic and the person has not looked at it (`auto.rs`): these cards are in Recorded or Decided too.
    Automatic,
}

impl Tab {
    pub fn parse(name: &str) -> Option<Tab> {
        match name {
            "unanswered" => Some(Tab::Unanswered),
            "recorded" => Some(Tab::Recorded),
            "decided" => Some(Tab::Decided),
            "all" => Some(Tab::All),
            "automatic" => Some(Tab::Automatic),
            _ => None,
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Tab::Unanswered => "unanswered",
            Tab::Recorded => "recorded",
            Tab::Decided => "decided",
            Tab::All => "all",
            Tab::Automatic => "automatic",
        }
    }

    /// What the page of the tab is read from. Recorded starts from the deliveries that wait (a few, by their index) and sorts them: left to the engine's guess it walks the answered cards newest first and looks for the
    /// few, which costs the more the more cards there are; the others read the cards by an index in the order asked.
    fn from(self) -> &'static str {
        match self {
            Tab::Recorded => "deliveries d CROSS JOIN cards c ON c.id = d.card",
            Tab::Automatic => "answers u CROSS JOIN cards c ON c.id = u.card LEFT JOIN deliveries d ON d.card = c.id",
            _ => "cards c LEFT JOIN deliveries d ON d.card = c.id",
        }
    }

    /// The condition of the tab on `c` (a card) and `d` (its delivery, which may be missing). `tab_of` says the same in code; a test keeps the two together.
    fn condition(self) -> &'static str {
        match self {
            Tab::Unanswered => "c.state = 'open'",
            Tab::Recorded => "(c.state = 'answered' AND d.state IN ('pending','waiting','stalled'))",
            Tab::Decided => "(c.state <> 'open' AND NOT (c.state = 'answered' AND coalesce(d.state, '') IN ('pending','waiting','stalled')))",
            Tab::All => "1",
            Tab::Automatic => "(u.by = 'auto' AND NOT EXISTS (SELECT 1 FROM answers later WHERE later.card = u.card AND later.seq > u.seq) AND c.state IN ('answered','done'))",
        }
    }
}

/// The one of the three tabs that holds a card with this state and this state of its delivery (`""` when the card has none).
pub fn tab_of(card_state: &str, delivery_state: &str) -> Tab {
    match card_state {
        "open" => Tab::Unanswered,
        "answered" if matches!(delivery_state, "pending" | "waiting" | "stalled") => Tab::Recorded,
        _ => Tab::Decided,
    }
}

/// How many cards each tab holds.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TabCounts {
    pub unanswered: i64,
    pub recorded: i64,
    pub decided: i64,
    pub all: i64,
    /// Of these the ones that were decided automatically and wait for the person to look at them.
    pub automatic: i64,
}

/// One line of a tab: what the board shows before a card is opened.
#[derive(Clone, Debug, PartialEq)]
pub struct Row {
    pub id: i64,
    pub title: String,
    pub state: String,
    pub asker: String,
    pub created_at: i64,
    pub updated_at: i64,
    /// The state of the delivery of the answer (`""` while the card was never answered).
    pub delivery: String,
    /// The words of the answer that stands (`""` while the card is open, or was withdrawn unanswered): the text of the option, or the person's own words; the first `ANSWER_SHOWN` characters.
    pub answer: String,
    /// Who gave it: `window`, `terminal`, `auto`... (`""` with no answer).
    pub by: String,
}

/// The most characters of an answer a row carries.
pub const ANSWER_SHOWN: usize = 160;

/// What a row is read from, in the order of `Row`; the options, the option and the note make the words of the answer.
const COLUMNS: &str = "c.id, c.title, c.state, c.asker, c.created_at, c.updated_at, coalesce(d.state, ''), c.options, \
    CASE c.state WHEN 'open' THEN '' ELSE coalesce((SELECT a.option FROM answers a WHERE a.card = c.id ORDER BY a.seq DESC LIMIT 1), '') END, \
    CASE c.state WHEN 'open' THEN '' ELSE coalesce((SELECT a.note FROM answers a WHERE a.card = c.id ORDER BY a.seq DESC LIMIT 1), '') END, \
    CASE c.state WHEN 'open' THEN '' ELSE coalesce((SELECT a.by FROM answers a WHERE a.card = c.id ORDER BY a.seq DESC LIMIT 1), '') END";

/// The words of the answer `option`: the note when the person wrote their own, the text of the option of the card, or the id where the option has no other words (a card of P01).
fn answer_words(options: &str, option: &str, note: &str) -> String {
    let words = if option == OTHER {
        note.to_string()
    } else {
        let list: serde_json::Value = serde_json::from_str(options).unwrap_or_default();
        list.as_array().into_iter().flatten().find(|o| o["id"] == option).and_then(|o| o["text"].as_str()).unwrap_or(option).to_string()
    };
    words.chars().take(ANSWER_SHOWN).collect()
}

impl Row {
    pub fn tab(&self) -> Tab {
        tab_of(&self.state, &self.delivery)
    }
}

/// Where a page of a tab goes on: the key of the last row read, `updated_at` then `id`. Written `<updated_at>.<id>`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Cursor {
    pub at: i64,
    pub id: i64,
}

impl Cursor {
    pub fn parse(text: &str) -> Option<Cursor> {
        let (at, id) = text.split_once('.')?;
        let (at, id) = (at.parse::<i64>().ok()?, id.parse::<i64>().ok()?);
        (at >= 0 && id >= 0).then_some(Cursor { at, id })
    }

    pub fn text(self) -> String {
        format!("{}.{}", self.at, self.id)
    }
}

/// The most rows of a page.
pub const MAX_PAGE: i64 = 200;

impl Board {
    /// The counts of the tabs, from the indexes (no card is read).
    pub fn tab_counts(&self) -> Result<TabCounts, Error> {
        let (unanswered, recorded, all): (i64, i64, i64) = self.conn.query_row(
            "SELECT (SELECT count(*) FROM cards WHERE state = 'open'), (SELECT count(*) FROM cards c JOIN deliveries d ON d.card = c.id WHERE c.state = 'answered' AND d.state IN ('pending','waiting','stalled')), (SELECT count(*) FROM cards)",
            [],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
        )?;
        Ok(TabCounts { unanswered, recorded, decided: all - unanswered - recorded, all, automatic: self.automatic_left()? })
    }

    /// A page of `tab`: the newest first, the rows after `after` (the first page when none), at most `limit` (1..=200). The cursor is the key of the last row when more rows follow, else none.
    pub fn tab_page(&self, tab: Tab, after: Option<Cursor>, limit: i64) -> Result<(Vec<Row>, Option<Cursor>), Error> {
        let limit = limit.clamp(1, MAX_PAGE);
        let from = after.unwrap_or(Cursor { at: i64::MAX, id: i64::MAX });
        let sql = format!(
            "SELECT {COLUMNS} FROM {} WHERE {} AND (c.updated_at, c.id) < (?1, ?2) ORDER BY c.updated_at DESC, c.id DESC LIMIT ?3",
            tab.from(),
            tab.condition()
        );
        let mut stmt = self.conn.prepare(&sql)?;
        let mut rows = stmt
            .query_map(params![from.at, from.id, limit + 1], |r| {
                let answer = answer_words(&r.get::<_, String>(7)?, &r.get::<_, String>(8)?, &r.get::<_, String>(9)?);
                Ok(Row { id: r.get(0)?, title: r.get(1)?, state: r.get(2)?, asker: r.get(3)?, created_at: r.get(4)?, updated_at: r.get(5)?, delivery: r.get(6)?, answer, by: r.get(10)? })
            })?
            .collect::<Result<Vec<_>, _>>()?;
        let more = rows.len() as i64 > limit;
        rows.truncate(limit as usize);
        let next = if more { rows.last().map(|r| Cursor { at: r.updated_at, id: r.id }) } else { None };
        Ok((rows, next))
    }

    /// How the engine reads a page of `tab` (the lines of `EXPLAIN QUERY PLAN`): a test keeps it on the indexes.
    #[cfg(test)]
    pub(super) fn tab_page_plan(&self, tab: Tab) -> Result<Vec<String>, Error> {
        let sql = format!(
            "EXPLAIN QUERY PLAN SELECT {COLUMNS} FROM {} WHERE {} AND (c.updated_at, c.id) < (?1, ?2) ORDER BY c.updated_at DESC, c.id DESC LIMIT ?3",
            tab.from(),
            tab.condition()
        );
        let mut stmt = self.conn.prepare(&sql)?;
        let lines = stmt.query_map(params![i64::MAX, i64::MAX, 51], |r| r.get::<_, String>(3))?.collect::<Result<Vec<_>, _>>()?;
        Ok(lines)
    }
}
