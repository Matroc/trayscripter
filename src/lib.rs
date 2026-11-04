//! trayscripter: a SwiftBar/xbar/BitBar-compatible system tray application.

pub mod app;
pub mod cli;
pub mod config;
mod fsutil;
pub mod icons;
pub mod menu;
pub mod metadata;
pub mod model;
pub mod parse;
pub mod platform;
pub mod plugin;
pub mod runner;
pub mod scheduler;
pub mod theme;
pub mod tray;
