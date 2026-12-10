//! AURORA core engine.
//!
//! Everything in this crate is deterministic, local and side-effect free except for:
//! * [`cleanup`], which moves files through a caller-supplied [`cleanup::Trasher`]
//!   (on macOS that is `FileManager.trashItem`), and
//! * [`history`], which writes the local SQLite audit log.
//!
//! No module in this crate deletes files permanently.

pub mod analyzer;
pub mod apps;
pub mod cancel;
pub mod cleanup;
pub mod devclean;
pub mod duplicates;
pub mod error;
pub mod explain;
pub mod history;
pub mod largefiles;
pub mod model;
pub mod paths;
pub mod rules;
pub mod safety;
pub mod startup;
pub mod system;
pub mod walk;

pub use cancel::{CancellationToken, ProgressCounters, ProgressSnapshot};
pub use error::{AuroraError, Result};
pub use model::*;
