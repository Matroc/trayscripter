#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

use anyhow::Result;

use trayscripter::{app, cli, config, logging};

fn main() {
    let args = match cli::parse(std::env::args().skip(1)) {
        Ok(args) => args,
        Err(e) => {
            eprintln!("trayscripter: {e}\n\n{}", cli::USAGE);
            std::process::exit(2);
        }
    };
    if args.help {
        print!("{}", cli::USAGE);
        return;
    }
    if args.version {
        // A nightly build names the commit it came from; a release build is
        // plain semver, because the same string is the tag and the bundle's
        // version.
        match option_env!("TRAYSCRIPTER_BUILD") {
            Some(build) if !build.is_empty() => {
                println!("trayscripter {}+{}", env!("CARGO_PKG_VERSION"), build)
            }
            _ => println!("trayscripter {}", env!("CARGO_PKG_VERSION")),
        }
        return;
    }
    if args.settings_window {
        logging::init("info");
        if let Err(e) = trayscripter::webview::run_settings_window() {
            log::error!("{e:#}");
            eprintln!("trayscripter: {e:#}");
            std::process::exit(1);
        }
        return;
    }

    if let Some(spec) = &args.menu_window {
        logging::init("info");
        let spec: trayscripter::control::MenuWindowSpec = match std::fs::read(spec)
            .map_err(|e| anyhow::anyhow!("cannot read the menu spec: {e}"))
            .and_then(|body| {
                serde_json::from_slice(&body).map_err(|e| anyhow::anyhow!("invalid spec: {e}"))
            }) {
            Ok(spec) => spec,
            Err(e) => {
                eprintln!("trayscripter: {e:#}");
                std::process::exit(1);
            }
        };
        // The same level the tray logs at, so both halves of one menu are in
        // the same place with the same detail. The logger is already installed
        // by the read above, so only the level can change.
        if !logging::set_level(&spec.log_level) {
            log::warn!(
                "menu spec asks for log level {:?}, which is not one; keeping info",
                spec.log_level
            );
        }
        if let Err(e) = trayscripter::webview::run_menu_window(&spec) {
            log::error!("{e:#}");
            eprintln!("trayscripter: {e:#}");
            std::process::exit(1);
        }
        return;
    }

    if args.register_scheme {
        // Registration needs no configuration: it describes the executable to
        // the desktop and nothing else.
        logging::init("info");
        if let Err(e) = trayscripter::url::register_scheme() {
            eprintln!("trayscripter: {e}");
            std::process::exit(1);
        }
        return;
    }

    let mut config = match config::Config::load_raw(args.config.as_deref()) {
        Ok(config) => config,
        Err(e) => {
            eprintln!("trayscripter: {e:#}");
            std::process::exit(1);
        }
    };
    let level = args.log_level.as_deref().unwrap_or(&config.log_level);
    if !config::valid_log_level(level) {
        eprintln!(
            "trayscripter: invalid log level {level:?}; use trace, debug, info, warn or error"
        );
        std::process::exit(2);
    }
    logging::init(level);
    config.normalize();

    if let Err(e) = run(&args, &config) {
        log::error!("{e:#}");
        eprintln!("trayscripter: {e:#}");
        std::process::exit(1);
    }
}

fn run(args: &cli::Args, config: &config::Config) -> Result<()> {
    // One-shot commands use the effective configuration; the tray process keeps
    // the file's value and receives the override separately, so a flag never
    // ends up written back to the user's configuration.
    let mut effective = config.clone();
    effective.set_plugin_dirs(args.plugin_dirs.clone());
    effective.normalize();
    cli::run(args, &effective)?;
    if let Some(action) = &args.trigger {
        // A compositor's key binding runs this: the chords a Wayland session
        // cannot grant natively live in the compositor's own configuration.
        let endpoint = trayscripter::control::read_endpoint()
            .map_err(|e| anyhow::anyhow!("no running instance: {e}"))?;
        return match trayscripter::control::send(
            &endpoint,
            &trayscripter::control::ControlRequest::Trigger {
                action: action.clone(),
            },
        ) {
            Ok(trayscripter::control::ControlResponse::Ok) => Ok(()),
            Ok(trayscripter::control::ControlResponse::Error { message }) => {
                anyhow::bail!("{message}")
            }
            Ok(other) => anyhow::bail!("unexpected answer: {other:?}"),
            Err(e) => Err(anyhow::anyhow!("cannot reach the running tray: {e}")),
        };
    }
    if let Some(url) = &args.url {
        // The tray does the work: this process only hands the URL over, so a
        // browser link reaches the same place a menu row does.
        let endpoint = trayscripter::control::read_endpoint()
            .map_err(|e| anyhow::anyhow!("no running instance: {e}"))?;
        return match trayscripter::control::send(
            &endpoint,
            &trayscripter::control::ControlRequest::Url { url: url.clone() },
        ) {
            Ok(trayscripter::control::ControlResponse::Ok) => {
                // The record a link leaves when its process has no console: the
                // whole URL, because a hostile one is what the log is for.
                log::info!("URL handed to the running tray: {url}");
                Ok(())
            }
            // The prompt is answered in the window or the browser tab, while
            // the event loop that services it stays free.
            Ok(trayscripter::control::ControlResponse::Confirming { id }) => {
                println!("trayscripter: a confirmation is waiting ({id})");
                Ok(())
            }
            Ok(trayscripter::control::ControlResponse::Error { message }) => {
                anyhow::bail!("{message}")
            }
            Ok(other) => anyhow::bail!("unexpected answer: {other:?}"),
            Err(e) => Err(anyhow::anyhow!("cannot reach the running tray: {e}")),
        };
    }
    if args.open_settings {
        // The menu is what usually reaches the configuration; a session where it
        // cannot open still needs a way in.
        let endpoint = trayscripter::control::read_endpoint()
            .map_err(|e| anyhow::anyhow!("no running instance: {e}"))?;
        return match trayscripter::control::send(
            &endpoint,
            &trayscripter::control::ControlRequest::OpenSettings,
        ) {
            Ok(trayscripter::control::ControlResponse::Ok) => Ok(()),
            Ok(trayscripter::control::ControlResponse::Error { message }) => {
                anyhow::bail!("{message}")
            }
            Ok(other) => anyhow::bail!("unexpected reply: {other:?}"),
            Err(e) => anyhow::bail!("{e}"),
        };
    }
    if args.dump.is_some()
        || args.dump_docs
        || args.render_tray.is_some()
        || args.render_menu.is_some()
        || args.render_settings
        || args.webview.is_some()
    {
        return Ok(());
    }
    app::run(
        config.clone(),
        args.config.clone(),
        args.plugin_dirs.clone(),
    )
}
