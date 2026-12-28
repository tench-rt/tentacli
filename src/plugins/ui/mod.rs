//! Interactive and debug frontends.

#[cfg(feature = "dbg-ui")]
pub mod dbg_ui;
#[cfg(feature = "tui")]
pub mod tui;
