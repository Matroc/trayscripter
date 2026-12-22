//! Loopback JSON control protocol between the tray process and the
//! configuration UI process.
//!
//! Six parts: `protocol` (the DTOs and the admission rules), `http` (the
//! connection, in either dialect), `server` (the listener and the endpoint
//! file), `service` (`App::handle_control`, one arm per request), `windows` (the
//! UI and menu processes) and `log_history` (the page's earlier runs).
//! Everything is re-exported here, so a caller keeps writing
//! `crate::control::…`.

use std::collections::BTreeMap;
use std::io::{BufRead, BufReader, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::mpsc;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};

use crate::app::UserEvent;
use crate::config::Config;
use crate::logging::LogEntry;
use crate::metadata::Metadata;
use crate::model::Output;
use crate::plugin::DisabledPlugin;
use crate::scheduler::{LastRun, RunError};

pub mod http;
pub mod log_history;
pub mod protocol;
pub mod server;
pub mod service;
pub mod snapshot;
pub mod windows;

pub use http::*;
pub use log_history::*;
pub use protocol::*;
pub use server::*;
pub use windows::*;

#[cfg(test)]
mod tests {
    use super::*;

    /// Send a request through the wire format and read back what the loop gets.
    fn roundtrip(request: &ControlRequest) -> serde_json::Value {
        let json = serde_json::to_value(request).unwrap();
        let wire = serde_json::json!({"token": "t", "request": json});
        let parsed: WireRequest = serde_json::from_value(wire).unwrap();
        serde_json::to_value(parsed.request).unwrap()
    }

    // Regression: the header-count check ran before the field split, so the
    // blank lines that terminate the block were counted as headers and a
    // request with exactly 64 fields was refused as "more than 64".
    #[test]
    fn a_request_with_exactly_the_header_cap_is_accepted() {
        for (count, allowed) in [(64usize, true), (65, false)] {
            let listener = TcpListener::bind("127.0.0.1:0").expect("a loopback listener");
            let addr = listener.local_addr().expect("an address");
            let client = std::thread::spawn(move || {
                use std::io::Write;
                let mut client = std::net::TcpStream::connect(addr).expect("a connection");
                let mut request = String::from("GET /settings HTTP/1.1\r\n");
                for index in 0..count {
                    request.push_str(&format!("x{index}: y\r\n"));
                }
                request.push_str("\r\n");
                client
                    .write_all(request.as_bytes())
                    .expect("a written request");
                client
            });
            let (mut stream, _) = listener.accept().expect("an accepted client");
            // This test presents no credential: it exercises the header caps,
            // so the body gate is out of its way.
            let parsed = read_http_request(&mut stream, |_| true);
            match allowed {
                true => match parsed {
                    Ok(request) => assert_eq!(request.headers.len(), count),
                    Err(error) => panic!("the cap includes this many fields: {error}"),
                },
                false => match parsed {
                    Ok(request) => panic!("refused, got {} headers", request.headers.len()),
                    Err(error) => assert!(error.contains("more than 64"), "{error}"),
                },
            }
            // Kept alive until the request is parsed: a closed socket would read
            // as a truncated request instead.
            drop(client.join().expect("the writer thread"));
        }
    }

    // Regression: the menu process used to survive its own close, because the
    // supervisor holds the `Child` in `wait()` and the tray then had nothing to
    // kill. The process is ended by pid, which does not depend on who holds the
    // handle.
    #[cfg(all(feature = "webview", target_os = "linux"))]
    #[test]
    fn killing_a_menu_process_ends_it_by_pid() {
        // The supervisor holds the `Child` in `wait()` for almost all of the
        // process's life, so the slot is empty and the signal can only go by pid.
        // The test builds the same shape and calls the same method the app does;
        // it keeps the handle only to reap what it started.
        let mut child = std::process::Command::new("/bin/sh")
            .arg("-c")
            .arg("sleep 30")
            .spawn()
            .expect("a shell must be started");
        let pid = child.id();
        let process = MenuProcess {
            child: std::sync::Arc::new(std::sync::Mutex::new(None)),
            closing: std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false)),
            pid: std::sync::Arc::new(std::sync::atomic::AtomicU32::new(pid)),
            running: std::sync::Arc::new(std::sync::atomic::AtomicBool::new(true)),
        };
        process.kill();
        assert!(
            process.closing.load(std::sync::atomic::Ordering::SeqCst),
            "a killed menu is marked as closed, so its supervisor stays quiet"
        );
        let status = child.wait().expect("the child must be reaped");
        assert!(
            !status.success(),
            "a killed process does not exit successfully"
        );
    }

    // Regression: the UI process used to be spawned with its stderr sent to
    // /dev/null and no exit status watched, so a UI that could not open a
    // window vanished with no log anywhere.
    #[test]
    fn a_failing_ui_child_reports_its_stderr_and_status() {
        let mut command = failing_child_command();
        command
            .stdin(std::process::Stdio::null())
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::piped());
        let mut child = command.spawn().unwrap();
        let stderr = child.stderr.take();
        let (status, lines) = wait_with_stderr(child, stderr);
        let status = status.expect("the child must be reaped");
        assert_eq!(status.code(), Some(3));
        // Both shells can leave incidental whitespace before a separator (`cmd`
        // keeps the space that preceded `&`), which says nothing about what this
        // measures: the lines, in their order, and the child's status.
        let lines: Vec<&str> = lines.iter().map(|line| line.trim_end()).collect();
        assert_eq!(lines, vec!["cannot connect to display", "second"]);
    }

    /// A child that writes two diagnostics to stderr and exits 3, in the shell
    /// the platform has.
    #[cfg(unix)]
    fn failing_child_command() -> std::process::Command {
        let mut command = std::process::Command::new("/bin/sh");
        // The shell's own locale warning would be a third stderr line on a host
        // without the caller's locale, which is nothing to do with what this test
        // measures.
        command
            .env("LC_ALL", "C")
            .arg("-c")
            .arg("echo 'cannot connect to display' >&2; echo second >&2; exit 3");
        command
    }

    /// Windows has no `/bin/sh`: the command interpreter writes the same two
    /// lines and sets the same exit code.
    ///
    /// No space precedes a redirection or a separator, because `cmd` keeps that
    /// space in what `echo` prints: `echo x 1>&2` writes `x ` and
    /// `echo x & echo y` writes `x `. Glued, it writes exactly the text.
    #[cfg(windows)]
    fn failing_child_command() -> std::process::Command {
        let mut command = std::process::Command::new("cmd");
        command
            .arg("/C")
            .arg("1>&2 echo cannot connect to display&1>&2 echo second&exit 3");
        command
    }

    #[test]
    fn requests_use_tagged_json() {
        assert_eq!(
            roundtrip(&ControlRequest::Snapshot),
            serde_json::json!({"type": "snapshot"})
        );
        assert_eq!(
            roundtrip(&ControlRequest::RefreshAll),
            serde_json::json!({"type": "refresh_all"})
        );
        assert_eq!(
            roundtrip(&ControlRequest::SetPluginEnabled {
                path: PathBuf::from("/p/a.1m.sh"),
                enabled: false,
            }),
            serde_json::json!({"type": "set_plugin_enabled", "path": "/p/a.1m.sh", "enabled": false})
        );
        assert_eq!(
            roundtrip(&ControlRequest::RemovePlugin {
                path: PathBuf::from("/p/a.1m.sh"),
            }),
            serde_json::json!({"type": "remove_plugin", "path": "/p/a.1m.sh"})
        );
        assert_eq!(
            roundtrip(&ControlRequest::Preview {
                plugin: "id".into()
            }),
            serde_json::json!({"type": "preview", "plugin": "id"})
        );
    }

    #[test]
    fn confirmation_requests_use_tagged_json() {
        assert_eq!(
            roundtrip(&ControlRequest::Confirmation { id: 7 }),
            serde_json::json!({"type": "confirmation", "id": 7})
        );
        assert_eq!(
            roundtrip(&ControlRequest::ResolveConfirmation {
                id: 7,
                accept: true,
                name: Some("x.1m.sh".into()),
                remember: None,
            }),
            serde_json::json!({
                "type": "resolve_confirmation",
                "id": 7,
                "accept": true,
                "name": "x.1m.sh",
                "remember": null,
            })
        );
        // The page always sends both, but a hand-written request may leave them
        // out: the defaults are "the name the prompt suggested" and "ask again".
        let bare: ControlRequest = serde_json::from_value(serde_json::json!({
            "type": "resolve_confirmation",
            "id": 7,
            "accept": false,
        }))
        .unwrap();
        match bare {
            ControlRequest::ResolveConfirmation { name, remember, .. } => {
                assert!(name.is_none());
                assert!(remember.is_none());
            }
            other => panic!("unexpected request: {other:?}"),
        }
        assert_eq!(
            roundtrip(&ControlRequest::PluginName {
                name: "x.1m.sh".into(),
                ephemeral: false,
                package: false,
            }),
            serde_json::json!({
                "type": "plugin_name",
                "name": "x.1m.sh",
                "ephemeral": false,
                "package": false
            })
        );
    }

    #[test]
    fn confirmation_responses_use_tagged_json() {
        let summary = crate::confirm::ConfirmationSummary {
            id: 3,
            kind: crate::confirm::ConfirmationKind::Install,
            intent: "Install a plugin as \"x.1m.sh\".".into(),
            rememberable: false,
            name: "x.1m.sh".into(),
            plugin: None,
            source: Some("https://example.com/x.1m.sh".into()),
            overwrite: false,
            preparing: false,
            warnings: vec!["read it".into()],
            variables: BTreeMap::new(),
            files: Vec::new(),
            danger: false,
        };
        let response = ControlResponse::Confirmation {
            confirmation: Some(Box::new(crate::confirm::Confirmation {
                summary,
                body: "#!/bin/sh\necho hi\n".into(),
                files: Vec::new(),
            })),
        };
        let json = serde_json::to_value(&response).unwrap();
        assert_eq!(json["type"], "confirmation");
        assert_eq!(
            json["confirmation"]["summary"]["kind"],
            serde_json::json!("install")
        );
        assert_eq!(json["confirmation"]["body"], "#!/bin/sh\necho hi\n");
        assert_eq!(
            serde_json::to_value(ControlResponse::Confirming { id: 3 }).unwrap(),
            serde_json::json!({"type": "confirming", "id": 3})
        );
        assert_eq!(
            serde_json::to_value(ControlResponse::PluginName {
                valid: true,
                taken: false,
            })
            .unwrap(),
            serde_json::json!({"type": "plugin_name", "valid": true, "taken": false})
        );
        // A mutation answers with the sentence both the log and the status line
        // carry, so neither has to guess at wording.
        assert_eq!(
            serde_json::to_value(ControlResponse::Notice {
                message: "removed plugin /p/a.1m.sh".into(),
            })
            .unwrap(),
            serde_json::json!({"type": "notice", "message": "removed plugin /p/a.1m.sh"})
        );
        assert_eq!(
            serde_json::to_value(ControlResponse::Renamed {
                name: "b".into(),
                message: "renamed plugin /p/a.1m.sh to /p/b.1m.sh".into(),
            })
            .unwrap(),
            serde_json::json!({
                "type": "renamed",
                "name": "b",
                "message": "renamed plugin /p/a.1m.sh to /p/b.1m.sh",
            })
        );
        // While the source is still being fetched there is nothing to show,
        // and the page waits.
        assert_eq!(
            serde_json::to_value(ControlResponse::Confirmation { confirmation: None }).unwrap(),
            serde_json::json!({"type": "confirmation", "confirmation": null})
        );
    }

    #[test]
    fn save_variables_uses_the_tagged_wire_format() {
        let json = roundtrip(&ControlRequest::SaveVariables {
            plugin: "/p/a.1m.sh".into(),
            values: BTreeMap::from([("COUNT".to_string(), "42".to_string())]),
        });
        assert_eq!(
            json,
            serde_json::json!({
                "type": "save_variables",
                "plugin": "/p/a.1m.sh",
                "values": {"COUNT": "42"},
            })
        );
        let parsed: ControlRequest = serde_json::from_value(json).unwrap();
        let ControlRequest::SaveVariables { plugin, values } = parsed else {
            panic!("expected SaveVariables");
        };
        assert_eq!(plugin, "/p/a.1m.sh");
        assert_eq!(values.get("COUNT").map(String::as_str), Some("42"));
    }

    #[test]
    fn save_config_roundtrips_a_whole_config() {
        let config = Config::default();
        let json = roundtrip(&ControlRequest::SaveConfig {
            config: Box::new(config.clone()),
        });
        assert_eq!(json["type"], "save_config");
        let parsed: ControlRequest = serde_json::from_value(json).unwrap();
        let ControlRequest::SaveConfig { config: parsed } = parsed else {
            panic!("expected SaveConfig");
        };
        assert_eq!(parsed.presentation_command, config.presentation_command);
        assert_eq!(parsed.environments, config.environments);
        assert_eq!(parsed.plugin_dirs, config.plugin_dirs);
    }

    /// A menu process sends the signature of the rows it shows, and the tray
    /// answers either the rows or "unchanged": that is what keeps the 700 ms
    /// poll from rebuilding an idle menu.
    #[test]
    fn the_rows_handshake_carries_a_signature() {
        assert_eq!(
            roundtrip(&ControlRequest::MenuRows {
                plugin: crate::plugin::PluginId::ephemeral("a"),
                applied: 7,
            }),
            serde_json::json!({
                "type": "menu_rows",
                "plugin": "ephemeral:a",
                "applied": 7
            })
        );
        assert_eq!(
            serde_json::to_value(ControlResponse::RowsUnchanged).unwrap(),
            serde_json::json!({"type": "rows_unchanged"})
        );
        assert_eq!(
            serde_json::to_value(ControlResponse::Rows {
                rows: "<div>".into(),
                dark: true,
                signature: 9,
            })
            .unwrap(),
            serde_json::json!({"type": "rows", "rows": "<div>", "dark": true, "signature": 9})
        );
        // An older peer that sends no signature is read as "nothing applied",
        // which asks for the rows rather than skipping them.
        let request: ControlRequest =
            serde_json::from_value(serde_json::json!({"type": "menu_rows", "plugin": "x"}))
                .expect("an older request still parses");
        assert!(matches!(
            request,
            ControlRequest::MenuRows { applied: 0, .. }
        ));
    }

    #[test]
    fn responses_are_tagged_and_errors_carry_a_message() {
        assert_eq!(
            serde_json::to_value(ControlResponse::Ok).unwrap(),
            serde_json::json!({"type": "ok"})
        );
        assert_eq!(
            serde_json::to_value(ControlResponse::Error {
                message: "nope".into()
            })
            .unwrap(),
            serde_json::json!({"type": "error", "message": "nope"})
        );
        let preview = serde_json::to_value(ControlResponse::Preview {
            png: vec![1, 2],
            width: 54,
            height: 22,
        })
        .unwrap();
        assert_eq!(
            preview,
            serde_json::json!({"type": "preview", "png": [1, 2], "width": 54, "height": 22})
        );
    }

    #[test]
    fn snapshots_round_trip_with_plugin_logs() {
        let snapshot = Snapshot {
            version: env!("CARGO_PKG_VERSION").into(),
            config_path: PathBuf::from("/c/config.toml"),
            config: Config::default(),
            plugin_dir_override: vec![PathBuf::from("/p")],
            log_path: PathBuf::from("/l/trayscripter.log"),
            log_start: 0,
            theme: "dark".into(),
            scale: 2.0,
            launch_defaults: LaunchDefaults {
                environment_command: "sh {script}".into(),
                environment_script: "#!/bin/sh\nexec {shebang} {plugin}\n".into(),
                environment_path: String::new(),
                presentation_command: "xterm -e {script}".into(),
                presentation_script: "#!/bin/sh\nexec {run:raw}\n".into(),
            },
            platform: "linux".into(),
            rich_unavailable: None,
            logs: vec![LogEntry {
                time: "t".into(),
                level: "INFO".into(),
                target: "trayscripter::app".into(),
                message: "started".into(),
                plugin: None,
            }],
            plugins: vec![PluginSnapshot {
                id: "/p/a.1m.sh".into(),
                name: "a".into(),
                name_part: "a".into(),
                interval_part: "1m".into(),
                entry: PathBuf::from("/p/a.1m.sh"),
                display_path: PathBuf::from("/p/a.1m.sh"),
                root: PathBuf::from("/p"),
                enabled: true,
                running: false,
                blocked: None,
                interval_secs: Some(60.0),
                schedule: "*/15 * * * * | nope".into(),
                schedule_errors: vec!["nope: expected 5 fields, got 1".into()],
                last_updated_ms: Some(1),
                last_frame_ms: None,
                next_due_ms: Some(2),
                error: None,
                output: Some(crate::parse::parse_output("H | x=1\n---\nA")),
                last_run: None,
                metadata: Metadata::default(),
                rendering: None,
                environment: BTreeMap::new(),
                variables: BTreeMap::new(),
                logs: vec![LogEntry {
                    time: "t".into(),
                    level: "DEBUG".into(),
                    target: "plugin:/p/a.1m.sh".into(),
                    message: "finished".into(),
                    plugin: Some("/p/a.1m.sh".into()),
                }],
            }],
            disabled_plugins: vec![DisabledPlugin {
                name: "b".into(),
                name_part: "b".into(),
                path: PathBuf::from("/p/b.1m.sh.disabled"),
            }],
            confirmation: None,
        };
        let json = serde_json::to_value(ControlResponse::Snapshot {
            snapshot: Box::new(snapshot),
        })
        .unwrap();
        assert_eq!(json["type"], "snapshot");
        let parsed: ControlResponse = serde_json::from_value(json).unwrap();
        let ControlResponse::Snapshot { snapshot } = parsed else {
            panic!("expected a snapshot");
        };
        assert_eq!(snapshot.plugins.len(), 1);
        assert_eq!(snapshot.plugins[0].logs.len(), 1);
        assert_eq!(
            snapshot.plugins[0].logs[0].plugin.as_deref(),
            Some("/p/a.1m.sh")
        );
        assert_eq!(snapshot.disabled_plugins[0].name, "b");
        assert_eq!(
            snapshot.plugins[0].schedule_errors,
            vec!["nope: expected 5 fields, got 1".to_string()]
        );
        assert_eq!(snapshot.plugins[0].schedule, "*/15 * * * * | nope");
        assert_eq!(
            snapshot.plugins[0].output.as_ref().unwrap().header[0].title,
            "H"
        );
    }

    #[test]
    fn tokens_must_match_exactly() {
        assert!(tokens_match("abc", "abc"));
        assert!(!tokens_match("abc", "abd"));
        assert!(!tokens_match("abc", "ab"));
    }

    /// The query value a ticket URL carries: what a browser or the window
    /// would send back.
    fn ticket_of(url: &str) -> String {
        url.split("ticket=")
            .nth(1)
            .and_then(|rest| rest.split('&').next())
            .expect("a ticket in the URL")
            .to_string()
    }

    #[test]
    fn a_ticket_opens_only_the_route_it_was_minted_for() {
        let tickets = Mutex::new(BTreeMap::new());
        let settings = ticket_url("127.0.0.1:9", &tickets, Ticket::Settings).unwrap();
        assert!(settings.contains("/settings?ticket="));
        let settings_ticket = ticket_of(&settings);
        // Asking the other route neither serves it nor spends it.
        assert!(redeem_ticket(&tickets, &settings_ticket, TicketRoute::Confirm).is_none());
        assert_eq!(
            redeem_ticket(&tickets, &settings_ticket, TicketRoute::Settings),
            Some(Ticket::Settings)
        );
        assert!(redeem_ticket(&tickets, &settings_ticket, TicketRoute::Settings).is_none());

        let confirm = ticket_url("127.0.0.1:9", &tickets, Ticket::Confirm(9)).unwrap();
        assert!(confirm.contains("/confirm?ticket="));
        assert!(confirm.contains("&confirm=9"));
        let confirm_ticket = ticket_of(&confirm);
        assert!(redeem_ticket(&tickets, &confirm_ticket, TicketRoute::Settings).is_none());
        assert_eq!(
            redeem_ticket(&tickets, &confirm_ticket, TicketRoute::Confirm),
            Some(Ticket::Confirm(9))
        );
    }

    /// A token minted for a prompt's page answers that prompt and asks about a
    /// name; everything else is the full token's business.
    #[test]
    fn a_scoped_token_may_only_answer_its_own_confirmation() {
        let scoped = Mutex::new(BTreeMap::from([("scoped".to_string(), 4u64)]));
        assert_eq!(scope_of("full", &scoped, "full"), Some(Scope::Full));
        assert_eq!(
            scope_of("full", &scoped, "scoped"),
            Some(Scope::Confirmation(4))
        );
        assert_eq!(scope_of("full", &scoped, "other"), None);

        let scope = Scope::Confirmation(4);
        assert!(scope_allows(scope, &ControlRequest::Confirmation { id: 4 }));
        assert!(scope_allows(
            scope,
            &ControlRequest::ResolveConfirmation {
                id: 4,
                accept: true,
                name: None,
                remember: None,
            }
        ));
        assert!(scope_allows(
            scope,
            &ControlRequest::PluginName {
                name: "x".into(),
                ephemeral: false,
                package: false,
            }
        ));
        assert!(!scope_allows(scope, &ControlRequest::Snapshot));
        assert!(!scope_allows(
            scope,
            &ControlRequest::Confirmation { id: 5 }
        ));
        assert!(!scope_allows(
            scope,
            &ControlRequest::ResolveConfirmation {
                id: 5,
                accept: true,
                name: None,
                remember: None,
            }
        ));
        assert!(!scope_allows(scope, &ControlRequest::ReloadPlugins));
        assert!(scope_allows(Scope::Full, &ControlRequest::Snapshot));

        // A token forgotten with its prompt is as good as none.
        scoped.lock().unwrap().remove("scoped");
        assert_eq!(scope_of("full", &scoped, "scoped"), None);
    }

    #[test]
    fn a_wayland_display_error_is_recognised() {
        assert!(crate::webview::is_wayland_display_error(&[
            "Gdk-Message: 12:00:00.000: Error 71 (Protocol error) dispatching to Wayland display."
                .into()
        ]));
        assert!(!crate::webview::is_wayland_display_error(&[
            "no display: :0".into()
        ]));
        assert!(!crate::webview::is_wayland_display_error(&[]));
    }

    #[test]
    fn hosts_outside_loopback_are_refused() {
        let bound = "127.0.0.1:41234";
        assert!(host_allowed("127.0.0.1:41234", bound));
        assert!(host_allowed("localhost:41234", bound));
        assert!(!host_allowed("evil.example:41234", bound));
        assert!(!host_allowed("127.0.0.1:9", bound));
        assert!(!host_allowed("", bound));
    }

    #[test]
    fn a_blank_line_ends_the_headers() {
        // The `\r\n\r\n` that ends the headers begins inside the last header
        // line, so the body starts at 27 of this request.
        assert_eq!(
            find_blank_line(b"GET / HTTP/1.1\r\nHost: a\r\n\r\nbody"),
            Some(27)
        );
        assert_eq!(find_blank_line(b"GET / HTTP/1.1\r\n"), None);
    }

    #[test]
    fn new_requests_use_the_tagged_wire_format() {
        assert_eq!(
            roundtrip(&ControlRequest::OpenSettings),
            serde_json::json!({"type": "open_settings"})
        );
        assert_eq!(
            roundtrip(&ControlRequest::PickFile),
            serde_json::json!({"type": "pick_file"})
        );
        assert_eq!(
            roundtrip(&ControlRequest::LogHistory),
            serde_json::json!({"type": "log_history"})
        );
        assert_eq!(
            roundtrip(&ControlRequest::OpenLogFile),
            serde_json::json!({"type": "open_log_file"})
        );
        assert_eq!(
            roundtrip(&ControlRequest::Url {
                url: "trayscripter://refreshallplugins".to_string()
            }),
            serde_json::json!({"type": "url", "url": "trayscripter://refreshallplugins"})
        );
    }

    /// The URL handed to another process must not carry the token: a command
    /// line is readable by every local user.
    #[test]
    fn the_page_url_carries_a_ticket_not_the_token() {
        let tickets: Mutex<BTreeMap<String, (Instant, Ticket)>> = Mutex::new(BTreeMap::new());
        let url = ticket_url("127.0.0.1:4242", &tickets, Ticket::Settings).expect("a ticket");
        assert!(
            url.starts_with("http://127.0.0.1:4242/settings?ticket="),
            "{url}"
        );
        let ticket = ticket_of(&url);
        assert_eq!(ticket.len(), 32, "a ticket is 16 random bytes in hex");
        assert!(tickets.lock().expect("tickets").contains_key(&ticket));
    }

    /// A ticket buys exactly one page load, and only for a while.
    #[test]
    fn a_ticket_is_spent_once_and_expires() {
        let tickets: Mutex<BTreeMap<String, (Instant, Ticket)>> = Mutex::new(BTreeMap::new());
        let url = ticket_url("127.0.0.1:4242", &tickets, Ticket::Settings).expect("a ticket");
        let ticket = ticket_of(&url);
        assert!(redeem_ticket(&tickets, &ticket, TicketRoute::Settings).is_some());
        assert!(
            redeem_ticket(&tickets, &ticket, TicketRoute::Settings).is_none(),
            "a second use must fail"
        );

        let stale: Mutex<BTreeMap<String, (Instant, Ticket)>> = Mutex::new(BTreeMap::new());
        stale.lock().expect("tickets").insert(
            "expired".to_string(),
            (Instant::now() - TICKET_TTL * 2, Ticket::Settings),
        );
        assert!(redeem_ticket(&stale, "expired", TicketRoute::Settings).is_none());
    }
}
