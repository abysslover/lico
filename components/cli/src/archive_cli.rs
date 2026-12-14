//! `lico archive` (`M25-P29`): the command is the component `lico-archive`'s. The executable reaches it through this module and not by naming the component in its own dispatch, because the dispatch is
//! the one file every test of the binary runs through: naming a component there would make every change of the component select the whole binary's tests (the rule of `tests/testmap.toml` is that a
//! component's consumers run their own tests only). The host starts the schedule that runs the command (`host.rs`).

pub use lico_archive::run;
