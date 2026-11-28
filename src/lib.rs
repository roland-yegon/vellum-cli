//! Vellum's reusable library components.
//!
//! The binary in `main.rs` is a thin shell over these modules; keeping the
//! editor logic in a library makes headless integration tests possible.

pub mod app;
pub mod config;
pub mod editor;
pub mod file;
pub mod input;
pub mod search;
pub mod syntax;
pub mod terminal;
pub mod ui;
