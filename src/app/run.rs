//! Starting the tray: the event loop, the sinks that feed it, and the platform
//! integrations installed before it runs.
//!
//! Everything here happens once, before the first event: the loop is built, the
//! control server starts, the tray and shortcut handlers are pointed at one
//! sink, and the `App` that will own the loop is built from the configuration.

use std::path::PathBuf;
use std::sync::Arc;
use std::time::{Duration, Instant};

use tao::event::{Event, StartCause};
use tao::event_loop::{ControlFlow, EventLoopBuilder};

use crate::app::{describe_staged, App, EventLoopSink, Origin, UserEvent};
use crate::config::Config;
use crate::control;
#[cfg(target_os = "linux")]
use crate::control::ControlRequest;
use crate::control::{ControlResponse, ControlServer};
use crate::tray;

pub fn run(
    config: Config,
    config_path: Option<PathBuf>,
    plugin_dir_override: Vec<PathBuf>,
) -> anyhow::Result<()> {
    // The renderer mitigation is an environment variable the engine's driver
    // reads when the first webview starts: the tray hosts `webview=true`
    // documents itself, so it needs the same protection the menu and settings
    // processes apply. A no-op off Linux.
    crate::webview::apply_webview_quirks();
    #[allow(unused_mut)]
    let mut event_loop = EventLoopBuilder::<UserEvent>::with_user_event().build();
    #[cfg(target_os = "macos")]
    {
        use tao::platform::macos::{ActivationPolicy, EventLoopExtMacOS};
        event_loop.set_activation_policy(ActivationPolicy::Accessory);
    }
    let monitor_scale = event_loop
        .primary_monitor()
        .map(|monitor| monitor.scale_factor())
        .unwrap_or(2.0);
    let scale = crate::tray::render::scale_for(Some(monitor_scale), config.tray_scale);
    // A notification's click is only delivered to a delegate that was in place
    // before it was posted.
    crate::platform::notifier().prepare();
    let sink: crate::events::Shared = Arc::new(EventLoopSink(event_loop.create_proxy()));
    let control = match ControlServer::start(sink.clone()) {
        Ok(server) => Some(server),
        Err(e) => {
            log::warn!("control server unavailable: {e:#}");
            None
        }
    };
    let config_path = config_path.unwrap_or_else(crate::config::default_config_path);
    // A first run writes the configuration once, so the platform's own launch
    // templates are there to read and edit instead of living only in the code.
    if !config_path.exists() {
        match config.write_to(&config_path) {
            Ok(()) => log::info!("wrote configuration {}", config_path.display()),
            Err(e) => log::warn!(
                "cannot write configuration {}: {e:#}",
                config_path.display()
            ),
        }
    }
    // The configuration file is the source of truth for both OS integrations:
    // an edit applies at the next start, a save applies at once. A failure is
    // not fatal. Only macOS is quiet about it: a development build there has no
    // bundle, so it would say so on every start.
    let quiet = cfg!(target_os = "macos");
    if let Err(e) = crate::platform::autostart().set_enabled(config.run_at_startup) {
        let message = format!(
            "cannot {} running at startup: {e}",
            if config.run_at_startup {
                "enable"
            } else {
                "disable"
            }
        );
        if quiet {
            log::debug!("{message}");
        } else {
            log::warn!("{message}");
        }
    }
    let applied = match config.url_access_level() {
        crate::url::Access::All => crate::url::register_scheme(),
        _ => crate::url::unregister_scheme(),
    };
    if let Err(e) = applied {
        if quiet {
            log::debug!("URL handler: {e}");
        } else {
            log::warn!("URL handler: {e}");
        }
    }
    // The sinks the tray icons report through. Linux items carry them; the
    // other platforms install a process-wide handler that feeds the same ones.
    let menu_proxy = sink.clone();
    let activate: tray::Activate = Arc::new(move |id| {
        let _ = menu_proxy.send_event(UserEvent::Menu(id));
    });
    let tray_proxy = sink.clone();
    let tray_events: tray::Sink = Arc::new(move |event| {
        let _ = tray_proxy.send_event(UserEvent::Tray(event));
    });
    #[cfg(not(target_os = "linux"))]
    {
        let menu = Arc::clone(&activate);
        tray_icon::menu::MenuEvent::set_event_handler(Some(
            move |event: tray_icon::menu::MenuEvent| {
                menu(event.id.0);
            },
        ));
        let events = Arc::clone(&tray_events);
        tray_icon::TrayIconEvent::set_event_handler(Some(move |event| {
            if let Some(event) = tray::convert(event) {
                events(event);
            }
        }));
    }
    let hotkey_proxy = sink.clone();
    global_hotkey::GlobalHotKeyEvent::set_event_handler(Some(
        move |event: global_hotkey::GlobalHotKeyEvent| {
            if event.state() == global_hotkey::HotKeyState::Pressed {
                let _ = hotkey_proxy.send_event(UserEvent::Hotkey(event.id()));
            }
        },
    ));
    let tick_proxy = sink.clone();
    std::thread::spawn(move || loop {
        std::thread::sleep(Duration::from_secs(1));
        if !tick_proxy.send_event(UserEvent::Tick) {
            break;
        }
    });

    // The grab covers the whole desktop, so the crop of one monitor can be
    // placed: the union of every monitor's rectangle.
    let desktop = event_loop
        .available_monitors()
        .map(|monitor| {
            let position = monitor.position();
            let size = monitor.size();
            (
                f64::from(position.x),
                f64::from(position.y),
                f64::from(size.width),
                f64::from(size.height),
            )
        })
        .reduce(|left, right| {
            let x = left.0.min(right.0);
            let y = left.1.min(right.1);
            let right_edge = (left.0 + left.2).max(right.0 + right.2);
            let bottom_edge = (left.1 + left.3).max(right.1 + right.3);
            (x, y, right_edge - x, bottom_edge - y)
        })
        .unwrap_or((0.0, 0.0, 1920.0, 1080.0));
    let mut app = App::new(
        config,
        config_path,
        plugin_dir_override,
        monitor_scale,
        sink,
        scale,
        control,
        tray_events,
        activate,
        desktop,
        crate::ephemeral::Store::new(),
    );
    event_loop.run(move |event, event_loop, control_flow| {
        *control_flow = ControlFlow::WaitUntil(app.host.next_deadline(Instant::now()));
        match event {
            Event::NewEvents(StartCause::Init) => {
                app.initialize();
            }
            Event::UserEvent(UserEvent::Menu(id)) => app.on_menu(event_loop, id),
            Event::UserEvent(UserEvent::Tray(event)) => app.on_tray(event_loop, event),
            Event::UserEvent(UserEvent::RunDone {
                plugin,
                result,
                reason,
                seq,
            }) => {
                let Some(index) =
                    app.host
                        .apply_result(&plugin, result, reason, seq, Instant::now())
                else {
                    return;
                };
                app.presentation.settle(
                    &app.host,
                    app.control.as_ref(),
                    app.control.is_some(),
                    event_loop,
                    index,
                );
            }
            Event::UserEvent(UserEvent::StreamFrame {
                plugin,
                seq,
                frame,
                truncated,
                reason,
            }) => {
                let Some(index) =
                    app.host
                        .apply_frame(&plugin, seq, &frame, truncated, reason, Instant::now())
                else {
                    return;
                };
                app.presentation.settle(
                    &app.host,
                    app.control.as_ref(),
                    app.control.is_some(),
                    event_loop,
                    index,
                );
            }
            Event::UserEvent(UserEvent::StreamEnded {
                plugin,
                seq,
                status,
                stderr,
                cancelled,
            }) => {
                let Some(index) = app.host.apply_stream_end(
                    &plugin,
                    seq,
                    status,
                    &stderr,
                    cancelled,
                    Instant::now(),
                ) else {
                    return;
                };
                app.presentation.settle(
                    &app.host,
                    app.control.as_ref(),
                    app.control.is_some(),
                    event_loop,
                    index,
                );
            }
            Event::UserEvent(UserEvent::Refresh { plugin, reason }) => {
                match app.host.position(&plugin) {
                    Some(index) => app.start_run(index, reason),
                    None => log::debug!("ignoring refresh for removed plugin {plugin}"),
                }
            }
            Event::UserEvent(UserEvent::PortalShortcut(chord)) => {
                let action_id = app.presentation.action_for_chord(&chord);
                match action_id.and_then(|id| app.presentation.action(&id)) {
                    Some(action) => app.dispatch(event_loop, action),
                    None => log::debug!("portal shortcut {chord} has no action"),
                }
            }
            Event::UserEvent(UserEvent::Hotkey(id)) => {
                let Some(action_id) = app.presentation.action_for(id) else {
                    log::debug!("global shortcut {id} has no registration");
                    return;
                };
                match app.presentation.action(&action_id) {
                    Some(action) => app.dispatch(event_loop, action),
                    None => log::debug!("global shortcut {action_id} has no action"),
                }
            }
            Event::UserEvent(UserEvent::Tick) => app.on_tick(),
            Event::UserEvent(UserEvent::Scheme { url }) => match crate::url::parse(&url) {
                Ok(command) => {
                    if let ControlResponse::Error { message } =
                        app.run_scheme_command(command, Origin::Internal, event_loop)
                    {
                        log::warn!("{message}");
                    }
                }
                Err(message) => log::warn!("{message}"),
            },
            Event::UserEvent(UserEvent::SchemeApplied { outcome, reload }) => match outcome {
                Ok(message) => {
                    log::info!("{message}");
                    if reload {
                        app.reload_plugins();
                    }
                }
                Err(message) => log::warn!("{message}"),
            },
            Event::UserEvent(UserEvent::SchemeDownloaded {
                name,
                body,
                exit_after,
            }) => match app.ephemeral.set(&name, &body, exit_after) {
                Ok(()) => {
                    log::info!("ephemeral plugin {name} set");
                    app.reload_plugins();
                }
                Err(message) => log::warn!("{message}"),
            },
            Event::UserEvent(UserEvent::ConfirmationReady { id, outcome }) => {
                let applies = app
                    .pending_confirmation
                    .as_ref()
                    .is_some_and(|pending| pending.summary.id == id);
                if !applies {
                    log::debug!("a confirmation closed before its plugin arrived");
                    return;
                }
                match outcome {
                    Ok((root, files)) => {
                        let dirs = app.config().plugin_dirs.clone();
                        let taken = |candidate: &str| {
                            dirs.first().is_some_and(|dir| dir.join(candidate).exists())
                        };
                        if let Some(pending) = app.pending_confirmation.as_mut() {
                            let named = pending.named;
                            // Only an inline body or a bare script URL is one
                            // file; a download that produced one file is still
                            // a package.
                            describe_staged(pending, files, root, named, false, &taken);
                        }
                    }
                    Err(message) => {
                        // A prompt whose code cannot be fetched has nothing to
                        // ask about: it is dropped, and the log says why.
                        let source = app
                            .pending_confirmation
                            .as_ref()
                            .and_then(|pending| pending.summary.source.clone())
                            .unwrap_or_default();
                        app.drop_confirmation();
                        log::warn!("cannot fetch {source}: {message}");
                    }
                }
            }
            Event::UserEvent(UserEvent::OpenWebView { plugin, request }) => {
                app.presentation
                    .open_webview(event_loop, &app.host, plugin, request);
            }
            Event::UserEvent(UserEvent::WebviewIpc { plugin, message }) => {
                app.on_webview_ipc(event_loop, &plugin, &message);
            }
            Event::UserEvent(UserEvent::WebviewZoom { plugin }) => {
                app.presentation.apply_document_zoom(&plugin);
            }
            Event::WindowEvent {
                window_id, event, ..
            } => app.presentation.on_window_event(window_id, event),
            Event::UserEvent(UserEvent::MenuProcessEnded { plugin }) => {
                // A process spawned since is a different menu and stays. An
                // entry whose process is gone can never be presented again, so
                // keeping it would silently eat every later click.
                app.presentation
                    .forget_dead_menu_process(&app.host, &plugin);
            }
            Event::UserEvent(UserEvent::MenuProcessFailed { plugin }) => {
                app.presentation.menu_process_failed(&app.host, &plugin);
            }
            Event::UserEvent(UserEvent::Control { request, reply }) => {
                // A chooser can stay open for minutes, so it runs off this
                // thread and answers when the person is done. Other platforms
                // present their dialogs on the main thread and keep the call
                // where it is.
                #[cfg(target_os = "linux")]
                let off_thread = matches!(
                    request,
                    ControlRequest::PickFile | ControlRequest::PickDirectory
                );
                #[cfg(not(target_os = "linux"))]
                let off_thread = false;
                if off_thread {
                    std::thread::spawn(move || {
                        let response = App::choose_on_thread(request);
                        if let Err(e) = reply.send(response) {
                            log::debug!("control reply dropped: {e}");
                        }
                    });
                } else {
                    let response = app.handle_control(request, Some(event_loop));
                    if let Err(e) = reply.send(response) {
                        log::debug!("control reply dropped: {e}");
                    }
                }
            }
            // macOS delivers a registered scheme as an Apple Event, not as a
            // command line, so the URL arrives here rather than in `main`.
            Event::Opened { urls } => {
                for url in urls {
                    match crate::url::parse(url.as_str()) {
                        Ok(command) => {
                            if let ControlResponse::Error { message } =
                                app.run_scheme_command(command, Origin::Handler, event_loop)
                            {
                                log::warn!("{message}");
                            }
                        }
                        Err(message) => log::warn!("{message}"),
                    }
                }
            }
            Event::LoopDestroyed => {
                if crate::webview::settings_window_is_separate() {
                    control::close_settings_window();
                }
                app.kill_all();
                app.control = None;
            }
            _ => {}
        }
    });
}
