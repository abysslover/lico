//! The tables of the board, as numbered migrations (`PRAGMA user_version` says how many have run). A change of the shape is a new entry at the end, never an edit of an old one.

/// Migration 1: the tables of P01. `tasks`, `edges` and `artifacts` come with the phases that use them.
const V1: &str = "
CREATE TABLE cards(
  id INTEGER PRIMARY KEY AUTOINCREMENT,
  ver INTEGER NOT NULL DEFAULT 1,
  title TEXT NOT NULL,
  body TEXT NOT NULL DEFAULT '',
  options TEXT NOT NULL DEFAULT '[]',
  state TEXT NOT NULL DEFAULT 'open' CHECK(state IN ('open','answered','done','withdrawn')),
  asker TEXT NOT NULL DEFAULT '',
  created_at INTEGER NOT NULL,
  updated_at INTEGER NOT NULL);
CREATE TABLE answers(
  seq INTEGER PRIMARY KEY AUTOINCREMENT,
  card INTEGER NOT NULL REFERENCES cards(id),
  option TEXT NOT NULL,
  note TEXT NOT NULL DEFAULT '',
  by TEXT NOT NULL,
  at INTEGER NOT NULL);
CREATE TABLE events(
  seq INTEGER PRIMARY KEY AUTOINCREMENT,
  at INTEGER NOT NULL,
  kind TEXT NOT NULL,
  card INTEGER,
  session TEXT NOT NULL DEFAULT '',
  body TEXT NOT NULL DEFAULT '');
CREATE TABLE notes(
  key TEXT PRIMARY KEY,
  ver INTEGER NOT NULL DEFAULT 1,
  text TEXT NOT NULL,
  updated_at INTEGER NOT NULL);

CREATE TRIGGER answers_no_update BEFORE UPDATE ON answers BEGIN SELECT RAISE(ABORT, 'append-only'); END;
CREATE TRIGGER answers_no_delete BEFORE DELETE ON answers BEGIN SELECT RAISE(ABORT, 'append-only'); END;
CREATE TRIGGER events_no_update BEFORE UPDATE ON events BEGIN SELECT RAISE(ABORT, 'append-only'); END;
CREATE TRIGGER events_no_delete BEFORE DELETE ON events BEGIN SELECT RAISE(ABORT, 'append-only'); END;
CREATE TRIGGER cards_no_delete BEFORE DELETE ON cards BEGIN SELECT RAISE(ABORT, 'never-deleted'); END;
CREATE TRIGGER notes_no_delete BEFORE DELETE ON notes BEGIN SELECT RAISE(ABORT, 'never-deleted'); END;

CREATE VIRTUAL TABLE card_fts USING fts5(title, body, content='cards', content_rowid='id');
CREATE TRIGGER cards_ai AFTER INSERT ON cards BEGIN
  INSERT INTO card_fts(rowid, title, body) VALUES (new.id, new.title, new.body); END;
CREATE TRIGGER cards_au AFTER UPDATE ON cards BEGIN
  INSERT INTO card_fts(card_fts, rowid, title, body) VALUES ('delete', old.id, old.title, old.body);
  INSERT INTO card_fts(rowid, title, body) VALUES (new.id, new.title, new.body); END;

CREATE VIRTUAL TABLE note_fts USING fts5(key, text, content='notes', content_rowid='rowid');
CREATE TRIGGER notes_ai AFTER INSERT ON notes BEGIN
  INSERT INTO note_fts(rowid, key, text) VALUES (new.rowid, new.key, new.text); END;
CREATE TRIGGER notes_au AFTER UPDATE ON notes BEGIN
  INSERT INTO note_fts(note_fts, rowid, key, text) VALUES ('delete', old.rowid, old.key, old.text);
  INSERT INTO note_fts(rowid, key, text) VALUES (new.rowid, new.key, new.text); END;

-- what was said by answers and events: written once, never changed, so a plain table of its own
CREATE VIRTUAL TABLE said_fts USING fts5(kind UNINDEXED, ref UNINDEXED, text);
CREATE TRIGGER answers_ai AFTER INSERT ON answers BEGIN
  INSERT INTO said_fts(kind, ref, text) VALUES ('answer', new.card, new.option || ' ' || new.note); END;
CREATE TRIGGER events_ai AFTER INSERT ON events BEGIN
  INSERT INTO said_fts(kind, ref, text) VALUES ('event', coalesce(new.card, ''), new.kind || ' ' || new.body); END;
";

/// Migration 2 (M27-P02): the card of the owner's dashboard (what the asker recommends, what happens if nobody decides, what the answer does not allow), the request key that makes a retried
/// ask the same card, the card a new one replaces, and `deliveries`: for each answered card where the telling stands (told count, state, time to the first ack, what the telling cost).
const V2: &str = "
ALTER TABLE cards ADD COLUMN recommendation TEXT NOT NULL DEFAULT '';
ALTER TABLE cards ADD COLUMN if_undecided TEXT NOT NULL DEFAULT '';
ALTER TABLE cards ADD COLUMN not_approved TEXT NOT NULL DEFAULT '';
ALTER TABLE cards ADD COLUMN req TEXT NOT NULL DEFAULT '';
ALTER TABLE cards ADD COLUMN replaces INTEGER REFERENCES cards(id);
CREATE UNIQUE INDEX cards_req ON cards(asker, req) WHERE req <> '';

CREATE TABLE deliveries(
  card INTEGER PRIMARY KEY REFERENCES cards(id),
  lineage TEXT NOT NULL,
  answered_at INTEGER NOT NULL,
  told INTEGER NOT NULL DEFAULT 0,
  last_told_at INTEGER NOT NULL DEFAULT 0,
  first_told_at INTEGER NOT NULL DEFAULT 0,
  state TEXT NOT NULL DEFAULT 'pending' CHECK(state IN ('pending','told','seen','started','done','stalled','waiting')),
  first_ack_at INTEGER NOT NULL DEFAULT 0,
  compacted INTEGER NOT NULL DEFAULT 0,
  turns_started INTEGER NOT NULL DEFAULT 0);
CREATE TRIGGER deliveries_no_delete BEFORE DELETE ON deliveries BEGIN SELECT RAISE(ABORT, 'never-deleted'); END;
";

/// Migration 3 (M27-P04 S7): a delivery counts as read (the state `stalled` goes: every such delivery is `told`), an answer can be changed (a new row of the same card, numbered by `rev`, with the person's
/// say whether the session is told), the asker can amend an answered card (it goes back to open and says who and why), and a delivery remembers which option the session was last told and whether a
/// change waits to be told as one line.
const V3: &str = "
ALTER TABLE answers ADD COLUMN rev INTEGER NOT NULL DEFAULT 1;
ALTER TABLE answers ADD COLUMN tell INTEGER NOT NULL DEFAULT 1;
ALTER TABLE cards ADD COLUMN amended_by TEXT NOT NULL DEFAULT '';
ALTER TABLE cards ADD COLUMN amend_note TEXT NOT NULL DEFAULT '';
ALTER TABLE deliveries ADD COLUMN told_option TEXT NOT NULL DEFAULT '';
ALTER TABLE deliveries ADD COLUMN change_due INTEGER NOT NULL DEFAULT 0;
UPDATE deliveries SET state = 'told' WHERE state = 'stalled';
UPDATE deliveries SET told_option = coalesce((SELECT a.option FROM answers a WHERE a.card = deliveries.card ORDER BY a.seq DESC LIMIT 1), '') WHERE told > 0;
";

/// Migration 4 (M27-P04c S0, measured with 100,000 cards): the indexes of the board's tabs and the answers of a card. Without them the four counts took 38 ms and a page of a tab up to 40 ms, and the answers of 200 cards
/// 447 ms (a scan of every answer for each card); with them 3.6 ms, 3 ms at the most, and 2.7 ms. Indexes only: no row changes, nothing is copied (a counter table is not needed).
const V4: &str = "
CREATE INDEX cards_state_updated ON cards(state, updated_at, id);
CREATE INDEX cards_updated ON cards(updated_at, id);
CREATE INDEX deliveries_state ON deliveries(state, card);
CREATE INDEX answers_card ON answers(card, seq);
";

/// Migration 5: index on `answers(at, by)` for fast automatic-since and period decision analytics.
const V5: &str = "
CREATE INDEX IF NOT EXISTS answers_at_by ON answers(at, by);
";

pub const MIGRATIONS: &[&str] = &[V1, V2, V3, V4, V5];
