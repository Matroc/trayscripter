//! trayscripter: a SwiftBar/xbar/BitBar-compatible system tray application.

pub mod app;
pub mod cli;
pub mod config;
pub mod control;
pub mod cron;
mod fsutil;
pub mod hotkey;
pub mod icons;
pub mod logging;
pub mod menu;
pub mod metadata;
pub mod model;
pub mod parse;
pub mod platform;
pub mod plugin;
pub mod portal;
pub mod runner;
pub mod scheduler;
pub mod settings;
pub mod stream;
pub mod terminal;
pub mod theme;
pub mod tray;
pub mod webview;
