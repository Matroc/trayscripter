#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

use anyhow::Result;

use trayscripter::{app, cli, config};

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
    setup_logging(level);
    config.set_plugin_dirs(args.plugin_dirs.clone());
    config.normalize();

    if let Err(e) = run(&args, &config) {
        log::error!("{e:#}");
        eprintln!("trayscripter: {e:#}");
        std::process::exit(1);
    }
}

fn run(args: &cli::Args, config: &config::Config) -> Result<()> {
    cli::run(args, config)?;
    if args.dump.is_some() || args.render_tray.is_some() {
        return Ok(());
    }
    app::run(config.clone())
}

fn setup_logging(level: &str) {
    let mut builder = env_logger::Builder::new();
    builder.parse_filters(&std::env::var("RUST_LOG").unwrap_or_else(|_| level.to_string()));
    #[cfg(all(windows, not(debug_assertions)))]
    {
        if let Some(dir) = trayscripter::platform::data_root() {
            let dir = dir.join("trayscripter").join("logs");
            if std::fs::create_dir_all(&dir).is_ok() {
                if let Ok(file) = std::fs::OpenOptions::new()
                    .create(true)
                    .append(true)
                    .open(dir.join("trayscripter.log"))
                {
                    builder.target(env_logger::Target::Pipe(Box::new(file)));
                }
            }
        }
    }
    let _ = builder.try_init();
}
