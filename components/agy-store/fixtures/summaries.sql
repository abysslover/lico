-- Makes summaries.db with the real SQLite library: sqlite3 summaries.db < summaries.sql
-- The table as agy makes it, with a column that was added later, in small pages, so that some rows overflow. Every conversation in it is invented.
PRAGMA page_size = 512;
CREATE TABLE `conversation_summaries` (`conversation_id` text,`title` text NOT NULL DEFAULT "",`preview` text NOT NULL DEFAULT "",`workspace_uris` text NOT NULL,`parent_conversation_id` text NOT NULL DEFAULT "",`nesting_depth` integer NOT NULL DEFAULT 0,`raw_summary` blob,PRIMARY KEY (`conversation_id`));
INSERT INTO conversation_summaries VALUES ('main', 'A title', 'the first words', '["file:///work/proj"]', '', 0, zeroblob(2000));
INSERT INTO conversation_summaries VALUES ('untitled', '', 'first line of it' || char(10) || 'second line', '["https://a.test/x","file:///work/a%20b%25/%ED%95%9C"]', '', 0, NULL);
INSERT INTO conversation_summaries VALUES ('bare', '', '', '', '', 0, NULL);
INSERT INTO conversation_summaries VALUES ('child', 'A task', '', '["file:///work/proj"]', 'main', 1, NULL);
INSERT INTO conversation_summaries VALUES ('deep', 'No parent named', '', 'not a list', '', 2, NULL);
ALTER TABLE conversation_summaries ADD COLUMN non_top_level NUMERIC NOT NULL DEFAULT 0;
INSERT INTO conversation_summaries VALUES ('below', 'Told by the flag', '', '["file:///work/bad%2"]', '', 0, zeroblob(530000), 1);
INSERT INTO conversation_summaries VALUES ('large', 'A long summary', '', '["file:///work/large"]', 'main', 1, zeroblob(3000), 0);
WITH RECURSIVE n(i) AS (SELECT 1 UNION ALL SELECT i + 1 FROM n WHERE i < 60) INSERT INTO conversation_summaries SELECT 'more-' || i, 'number ' || i, '', '["file:///work/more"]', '', 0, zeroblob(i * 40), 0 FROM n;
