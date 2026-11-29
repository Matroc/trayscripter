//! trayscripter: a SwiftBar/xbar/BitBar-compatible system tray application.

// Three desktop platforms have a tray, a URL handler and a menu; the `cfg(unix)`
// arms elsewhere cover their shared code, not a fourth target.
#[cfg(not(any(target_os = "linux", target_os = "macos", windows)))]
compile_error!("trayscripter supports Linux, macOS and Windows");

pub mod app;
pub mod appicon;
pub mod autostart;
pub mod cli;
pub mod config;
pub mod confirm;
pub mod control;
pub mod cron;
pub mod ephemeral;
pub mod events;
pub mod exec;
mod fsutil;
pub mod glob;
pub mod hex;
pub mod host;
pub mod hotkey;
pub mod icons;
pub mod install;
pub mod jobs;
pub mod logging;
pub mod menu;
pub mod metadata;
pub mod model;
pub mod notify;
pub mod package;
pub mod params;
pub mod parse;
pub mod permission;
pub mod platform;
pub mod plugin;
pub mod portal;
pub mod present;
pub mod process;
pub mod runner;
pub mod scheduler;
pub mod settings;
pub mod store;
pub mod stream;
pub mod terminal;
pub mod theme;
pub mod tray;
pub mod url;
pub mod webview;
