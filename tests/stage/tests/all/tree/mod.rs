//! Guards of the source tree: they read the text of the tracked files and start no program of Lico. They run at every commit, whatever changed.

mod characters;
mod commit;
mod files;
mod forms;
mod notices;
mod size;
mod solid;
pub mod sources;
mod versions;
