//! The window of the app.

mod card;
mod commands;
mod dialogs;
mod document;
mod elements;
mod find;
mod list;
mod margin;
mod notices;
mod palette;
mod panel;
mod shell;
mod sidebar;
mod state_band;
mod status_bar;
#[cfg(test)]
mod tests;
mod title_bar;
mod welcome;

pub use shell::Shell;
