//! The public names the host and the window use, one line each: removing or renaming one is red here, in the component, not in the host.

#[test]
fn the_names_of_bot_find_and_root_are_there() {
    use lico_search::bot_find as m;
    let _ = m::DEFAULT_LIMIT;
    let _ = m::MAX_LIMIT;
    let _ = m::MAX_QUERY;
    let _ = m::MAX_TERM;
    let _ = m::MAX_TERMS;
    let _ = std::mem::size_of::<m::Terms>();
    let _ = m::changed_at;
    let _ = m::clean;
    let _ = m::fold;
    let _ = m::key_line;
    let _ = m::redact;
    let _ = m::snippet;
    let _ = lico_search::lower_priority;
}

#[test]
fn the_names_of_hist_corpus_are_there() {
    use lico_search::hist_corpus as m;
    let _ = m::DOC_BYTES;
    let _ = m::MANIFEST_BYTES;
    let _ = m::MAX_DOCS;
    let _ = m::MAX_UNITS;
    let _ = m::NARROW_WORDS;
    let _ = m::OPEN_TEXT_BYTES;
    let _ = m::READ_BYTES;
    let _ = m::UNIT_BYTES;
    let _ = std::mem::size_of::<m::Kind>();
    let _ = std::mem::size_of::<m::Manifest>();
    let _ = std::mem::size_of::<m::Packer>();
    let _ = std::mem::size_of::<m::Stamp>();
    let _ = std::mem::size_of::<m::Unit>();
    let _ = m::cover;
    let _ = m::cover_usable;
    let _ = m::dir;
    assert_eq!(m::doc_text(["a", "b"]).is_some(), true, "a list of sayings is turned into one text");
    let _ = m::forget;
    let _ = m::handle_ok;
    let _ = m::load;
    let _ = m::load_any;
    let _ = m::make_dir;
    let _ = m::narrow;
    let _ = m::opened_in;
    let _ = m::read_open_text;
    let _ = m::store;
    let _ = m::sweep;
    let _ = m::usable;
    let _ = m::warm;
}

#[test]
fn the_names_of_hist_pieces_are_there() {
    use lico_search::hist_pieces as m;
    let _ = m::MAX_PIECES;
    let _ = m::PIECES_TEXT;
    let _ = std::mem::size_of::<m::Pieces>();
    let _ = m::bound;
}
