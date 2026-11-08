#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

use anyhow::Result;

use trayscripter::{app, cli, config, logging, ui};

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
        println!("trayscripter {}", env!("CARGO_PKG_VERSION"));
        return;
    }
    if args.ui {
        logging::init("info");
        let endpoint = args.endpoint.clone().unwrap_or_default();
        if let Err(e) = ui::run(&endpoint, args.ui_tab.as_deref()) {
            log::error!("{e:#}");
            eprintln!("trayscripter: {e:#}");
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
    if args.dump.is_some()
        || args.render_tray.is_some()
        || args.render_menu.is_some()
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
