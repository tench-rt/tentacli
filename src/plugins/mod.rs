//! Built-in plugins grouped like the Cargo features.

pub mod games;
pub mod ui;
pub mod utils;

// Keep the original public module paths for downstream plugins.
pub use games::*;
#[cfg(any(feature = "tui", feature = "dbg-ui"))]
pub use ui::*;
pub use utils::*;
