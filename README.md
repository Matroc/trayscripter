# trayscripter

A native system-tray application that runs SwiftBar, xbar and BitBar plugins unchanged on Linux, macOS and Windows. One tray icon per plugin, a native dropdown menu, timers from the plugin filename, metadata and variables, and the usual action pipeline.

M1 implements native menus. Rich formatting, webview dropdowns, a configuration UI and the other items in `ARCHITECTURE.md` are planned but unscheduled.

## Install

### Nix flake

```nix
{
  inputs.trayscripter.url = "github:trayscripter/trayscripter";
}
```

With Home Manager:

```nix
{
  imports = [ inputs.trayscripter.homeManagerModules.default ];

  programs.trayscripter = {
    enable = true;
    pluginDirs = [ "${config.home.homeDirectory}/.local/share/trayscripter/Plugins" ];
    settings = {
      timeout_secs = 120;
      tray_scale = 1.0;
    };
  };
}
```

The module writes `~/.config/trayscripter/config.toml` and installs a systemd user service on Linux or a launchd agent on macOS.

### Release binaries

Tagged builds are produced by `.github/workflows/release.yml` for Linux x86_64, macOS aarch64 and Windows x86_64. macOS artifacts are `.app` bundles with `LSUIElement` set, so no Dock icon appears.

## Plugin folder

| OS | Default folder |
|---|---|
| Linux | `$XDG_DATA_HOME/trayscripter/Plugins` (`~/.local/share/trayscripter/Plugins`) |
| macOS | `~/Library/Application Support/trayscripter/Plugins` |
| Windows | `%LOCALAPPDATA%\trayscripter\Plugins` |

Point the app elsewhere with `plugin_dirs` in the config file or `--plugin-dir` on the command line. The macOS SwiftBar folder can be selected the same way.

## Configuration

Config path: `--config`, else `$XDG_CONFIG_HOME/trayscripter/config.toml`, `~/Library/Application Support/trayscripter/config.toml` on macOS, or `%APPDATA%\trayscripter\config.toml` on Windows.

```toml
plugin_dirs = ["~/plugins"]
timeout_secs = 120
auto_chmod = true
log_level = "info"
tray_scale = 1.0
shell = ""
windows_bash = ""
overrides = [
  { path = "**/disabled.*", enabled = false },
]
```

`shell` overrides the login shell used on Unix. `windows_bash` must point at Bash (for example Git Bash) for plugins whose shebang names an interpreter that is not available on Windows; without it those plugins fail with `plugin has no runnable interpreter: set windows_bash`. No interpreter shims are added.

## Command line

```
trayscripter --help
trayscripter --dump path/to/plugin.1m.sh
trayscripter --render-tray path/to/plugin.1m.sh --out /tmp/tray.png
trayscripter --plugin-dir testdata/plugins --log-level debug
```

`--dump` prints the parsed header and menu as JSON. `--render-tray` renders the first header line as a PNG, matching the Linux/Windows tray pixmap.

## Development

```sh
cargo fmt --check
cargo clippy --all-targets -- -D warnings
cargo test
cargo run -- --plugin-dir testdata/plugins --log-level debug
```

`ARCHITECTURE.md` is the ground truth for the design, feature status and milestones. `AGENTS.md` is the working agreement; `PROBLEMS.md` records defects.

## License and attribution

MIT. Parser, parameter, metadata and menu-tree semantics are ported from SwiftBar and xbar; see `NOTICE`. Bundled Phosphor icon fonts are MIT licensed.
