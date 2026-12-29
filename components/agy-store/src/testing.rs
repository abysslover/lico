//! The stores that `make-agy-fixtures` writes with the real SQLite library, for whoever tests with the component (the unit tests of the reader and the tests of a
//! module that reads through it). Nothing here is a file of the owner's: every conversation in them is invented. Never in the production build.

/// A conversation of 40 turns in a file of small pages (512 bytes), so that the table is a tree of several levels and some steps overflow.
pub const PAGED: &[u8] = include_bytes!("../fixtures/paged.db");
/// What was said in `PAGED`, oldest first, as `make-agy-fixtures` wrote it down.
pub const PAGED_SAID: &str = include_str!("../fixtures/paged.json");
/// A store of another shape, which is refused.
pub const OTHER: &[u8] = include_bytes!("../fixtures/other.db");
/// A conversation whose last answer the program is still writing (status 1).
pub const RUNNING: &[u8] = include_bytes!("../fixtures/running.db");
/// The same conversation as `PAGED` as a program that is writing it leaves it: the last 14 steps only in the log `LOG`.
pub const WALLED: &[u8] = include_bytes!("../fixtures/walled.db");
/// The write-ahead log of `WALLED`.
pub const LOG: &[u8] = include_bytes!("../fixtures/walled.db-wal");
/// A store in the layout that was measured on the real stores (`user_version` 1 and the table text of `agy`).
pub const MEASURED: &[u8] = include_bytes!("../fixtures/measured.db");
/// The same header as `MEASURED` and another text of the table, which is refused.
pub const LAYOUT: &[u8] = include_bytes!("../fixtures/layout.db");
/// `MEASURED` with a saying of step format 1, which is refused.
pub const FORMAT: &[u8] = include_bytes!("../fixtures/format.db");
/// The list the program keeps of its conversations, made by `fixtures/summaries.sql`: a column that was added later, a row over the bound, rows that overflow.
pub const SUMMARIES: &[u8] = include_bytes!("../fixtures/summaries.db");

/// The type of a step of a tool, which says nothing.
pub const TOOL: i64 = 132;
/// The bytes of a page of a store that `store` makes.
const PAGE: usize = 1024;

/// A store of invented steps, for what no fixture has: a text of megabytes, thousands of steps, a saying that was left unfinished. Each step is its type (14 the person, 15 the program, `TOOL`), its status (1:
/// not finished, 3: finished) and its words, and its place in the list is its number; every step has a page of its own. (The bytes are written here and not by the SQLite library, which this component does not
/// carry: `PRAGMA integrity_check` of the real one found nothing in them, 2026-12-29.)
pub fn store(steps: &[(i64, i64, &str)]) -> Vec<u8> {
    const TABLE: &str = "CREATE TABLE `steps` (`idx` integer,`step_type` integer,`status` integer,`step_payload` blob,PRIMARY KEY (`idx`))";
    let mut pages = vec![Vec::new(), Vec::new()]; // the first has the schema, the second is the root of the table
    let mut level: Vec<(u32, i64)> = Vec::new(); // the pages of a level of the tree, each with its highest step
    for (idx, (kind, status, words)) in steps.iter().enumerate() {
        let said = if *kind == 14 { message(19, &message(2, words.as_bytes())) } else { message(20, &message(1, words.as_bytes())) };
        let body = [vec![8, *kind as u8 & 0x7f], said].concat();
        let head = [vec![0, 2, 1], varint(12 + 2 * body.len() as u64)].concat();
        let record = [vec![head.len() as u8 + 1], head, (*kind as i16).to_be_bytes().to_vec(), vec![*status as u8], body].concat();
        let cell = cell(&mut pages, idx as u64, &record);
        let page = page(0x0d, 0, None, &[cell]);
        if steps.len() == 1 {
            pages[1] = page;
        } else {
            pages.push(page);
            level.push((pages.len() as u32, idx as i64));
        }
    }
    let inner = |of: &[(u32, i64)]| {
        let (last, first) = of.split_last().expect("a page of the tree has pages below it");
        page(0x05, 0, Some(last.0), &first.iter().map(|(at, key)| [at.to_be_bytes().to_vec(), varint(*key as u64)].concat()).collect::<Vec<_>>())
    };
    while level.len() > 50 {
        let many = (2..=50).rev().find(|many| level.len() % many != 1).unwrap_or(50); // (SQLite has no page of a tree with one alone below it)
        let mut above = Vec::new();
        for of in level.chunks(many) {
            pages.push(inner(of));
            above.push((pages.len() as u32, of[of.len() - 1].1));
        }
        level = above;
    }
    match (level.is_empty(), steps.is_empty()) {
        (false, _) => pages[1] = inner(&level),
        (true, true) => pages[1] = page(0x0d, 0, None, &[]),
        (true, false) => {}
    }
    let text = |text: &str| varint(13 + 2 * text.len() as u64);
    let head = [text("table"), text("steps"), text("steps"), vec![1], text(TABLE)].concat();
    let schema = [vec![head.len() as u8 + 1], head, b"tablestepssteps\x02".to_vec(), TABLE.as_bytes().to_vec()].concat();
    let cell = cell(&mut pages, 1, &schema);
    pages[0] = page(0x0d, 100, None, &[cell]);
    let mut header = b"SQLite format 3\0".to_vec();
    header.extend((PAGE as u16).to_be_bytes());
    header.extend([1, 1, 0, 64, 32, 32]);
    // the change counter, the size in pages, no free page, the schema (its number and its format), nothing of the cache and of a vacuum, UTF-8, no version of the program
    header.extend([1, pages.len() as u32, 0, 0, 1, 4, 0, 0, 1, 0, 0, 0].iter().flat_map(|n| n.to_be_bytes()));
    header.resize(92, 0);
    header.extend([1u32, 3_045_000].iter().flat_map(|n| n.to_be_bytes()));
    pages[0][..100].copy_from_slice(&header);
    pages.concat()
}

/// A number as SQLite writes it: seven bits at a time, the high ones first.
fn varint(n: u64) -> Vec<u8> {
    let mut out = vec![(n & 0x7f) as u8];
    let mut rest = n >> 7;
    while rest > 0 {
        out.insert(0, (rest & 0x7f) as u8 | 0x80);
        rest >>= 7;
    }
    out
}

/// A field of protobuf that holds bytes: here a number has its low bits first.
fn message(field: u64, bytes: &[u8]) -> Vec<u8> {
    let number = |mut n: u64| {
        let mut out = Vec::new();
        while n > 0x7f {
            out.push((n & 0x7f) as u8 | 0x80);
            n >>= 7;
        }
        out.push(n as u8);
        out
    };
    [number(field << 3 | 2), number(bytes.len() as u64), bytes.to_vec()].concat()
}

/// The cell of a row; what does not fit its page goes into a chain of pages of its own.
fn cell(pages: &mut Vec<Vec<u8>>, rowid: u64, payload: &[u8]) -> Vec<u8> {
    let (most, least) = (PAGE - 35, (PAGE - 12) * 32 / 255 - 23);
    let mut cell = [varint(payload.len() as u64), varint(rowid)].concat();
    if payload.len() <= most {
        cell.extend(payload);
        return cell;
    }
    let fits = least + (payload.len() - least) % (PAGE - 4);
    let (local, rest) = payload.split_at(if fits <= most { fits } else { least });
    cell.extend(local);
    cell.extend((pages.len() as u32 + 1).to_be_bytes());
    let chunks = rest.chunks(PAGE - 4);
    let last = chunks.len() - 1;
    for (k, part) in chunks.enumerate() {
        let next = if k == last { 0 } else { pages.len() as u32 + 2 };
        let mut page = [next.to_be_bytes().to_vec(), part.to_vec()].concat();
        page.resize(PAGE, 0);
        pages.push(page);
    }
    cell
}

/// A page of a tree with its cells at its end; `from` is where its header stands, `right` the last page below it.
fn page(kind: u8, from: usize, right: Option<u32>, cells: &[Vec<u8>]) -> Vec<u8> {
    let mut page = vec![0u8; PAGE];
    let (mut end, mut places) = (PAGE, Vec::new());
    for cell in cells {
        end -= cell.len();
        page[end..end + cell.len()].copy_from_slice(cell);
        places.extend((end as u16).to_be_bytes());
    }
    let head = [vec![kind, 0, 0], (cells.len() as u16).to_be_bytes().to_vec(), (end as u16).to_be_bytes().to_vec(), vec![0], right.map_or(Vec::new(), |at| at.to_be_bytes().to_vec()), places].concat();
    page[from..from + head.len()].copy_from_slice(&head);
    page
}
