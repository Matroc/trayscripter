//! Launch templates: the environment layer and the presentation layer.
//!
//! A plugin or a `bash=` action runs in two composed layers. The *environment*
//! pair (`command`, `script`, per named environment) decides where the script
//! runs — the local shell, MSYS2, WSL2, a container, a remote host. The
//! *presentation* pair (`presentation_command`, `presentation_script`) decides
//! which window shows a `terminal=true` action, and wraps the environment:
//! presentation → environment → script.
//!
//! Both are text the user can read and edit, so a platform quirk (Terminal.app
//! needs its shell warmed up before it takes a command) is visible in the
//! template instead of being a branch in this program.

use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, SystemTime};

/// Why a launch could not be prepared.
///
/// The variants are what a caller can act on — a missing entry is not a
/// template typo — and `Display` keeps every sentence the UI shows.
#[derive(Debug)]
pub enum LaunchError {
    /// The plugin's own file is not there.
    ScriptMissing(std::path::PathBuf),
    /// A template that cannot be rendered: an unknown placeholder, a bad
    /// modifier, an unterminated quote, a placeholder with no closing brace.
    Template(String),
    /// The plugin's text could not be read for `{script_body}`.
    ScriptBody {
        path: std::path::PathBuf,
        source: std::io::Error,
    },
    /// The body file could not be written; the sentence is built where the
    /// failure happens, because a directory, a file and a chmod fail differently.
    BodyFile(String),
    /// No candidate of the environment's command could be started.
    NoCandidate(String),
}

impl std::fmt::Display for LaunchError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::ScriptMissing(path) => {
                write!(f, "cannot start plugin: {} is not there", path.display())
            }
            Self::Template(message) => f.write_str(message),
            Self::ScriptBody { path, source } => {
                write!(f, "cannot read {}: {source}", path.display())
            }
            Self::BodyFile(message) => f.write_str(message),
            Self::NoCandidate(command) => write!(
                f,
                "no environment command from {command:?} could be started; set the environment's command or path"
            ),
        }
    }
}

impl std::error::Error for LaunchError {}

/// Age at which a launcher left behind by a crashed run is deleted.
const LAUNCHER_MAX_AGE: Duration = Duration::from_secs(600);

/// Largest shebang line read from a script.
const SHEBANG_CAP: usize = 4096;

/// Largest script body a template may embed. A plugin's entry is read into
/// memory only for a template that asks for it.
const SCRIPT_BODY_CAP: usize = 1_048_576;

/// How a substituted value is protected for whoever reads the text.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Quoting {
    /// One POSIX shell word: `'…'`.
    Shell,
    /// One AppleScript string literal: `"…"`.
    AppleScript,
    /// One `cmd.exe` argument: bare when simple, otherwise `"…"`.
    Cmd,
    /// Nothing: the value is one argv entry already.
    Argv,
}

/// The language a launcher body is written in, which picks its extension.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Language {
    /// POSIX shell, run by `sh`.
    Shell,
    /// AppleScript, run by `osascript`.
    AppleScript,
    /// A `cmd.exe` batch file.
    Batch,
}

impl Language {
    fn extension(self) -> &'static str {
        match self {
            Self::Shell => "sh",
            Self::AppleScript => "applescript",
            Self::Batch => "cmd",
        }
    }
}

/// Which template is being rendered. Each layer names the things it knows:
/// a command names the written body (`{script}`), a body names the plugin
/// (`{plugin}`), and presentation commands name the body too.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Context {
    /// An environment's `command`: how the body file is started.
    Command,
    /// An environment's `script`: the body itself, which runs the plugin.
    Body,
    /// `presentation_command`: how the presentation body file is started.
    PresentationCommand,
    /// `presentation_script`: the body that opens the window.
    PresentationScript,
}

/// Placeholders a command template understands: the body file it starts, or
/// the body itself when the command has to carry it somewhere (`ssh`).
const COMMAND_NAMES: [&str; 8] = [
    "script",
    "script_dir",
    "script_name",
    "script_posix",
    "script_text",
    "cwd",
    "cwd_posix",
    "path",
];

/// Placeholders a body understands: the plugin it runs.
const BODY_NAMES: [&str; 14] = [
    "plugin",
    "plugin_dir",
    "plugin_name",
    "plugin_rel",
    "plugin_posix",
    "args",
    "cwd",
    "cwd_posix",
    "path",
    "shebang",
    "shebang_abs",
    "shebang_raw",
    "script_body",
    "command",
];

/// Presentation bodies name the line the host runs.
const PRESENTATION_SCRIPT_NAMES: [&str; 1] = ["run"];

/// Names `:slash` applies to: converting a path's separators only means
/// something for a path.
const PATH_NAMES: [&str; 12] = [
    "script",
    "script_dir",
    "script_posix",
    "plugin",
    "plugin_dir",
    "plugin_name",
    "plugin_rel",
    "plugin_posix",
    "cwd",
    "cwd_posix",
    "path",
    "shebang_abs",
];

/// The sentence for a name this layer does not have, when an earlier version
/// of the configuration used it: a rename is a migration, not a discovery.
fn migration_hint(name: &str, context: Context) -> Option<&'static str> {
    match name {
        "launcher" | "launcher_posix" | "launcher_dir" | "launcher_name" => Some(
            "it is called {script} now: the body written for this environment, in a command template",
        ),
        "stdin" => Some("the body is always written to a file and named by {script}"),
        "script" | "script_dir" | "script_name" | "script_posix" | "script_dir_posix"
            if context == Context::Body =>
        {
            Some("inside a body the plugin is named by {plugin}, {plugin_dir} or {plugin_name}")
        }
        _ => None,
    }
}

/// The values a template is rendered with.
pub struct Values<'a> {
    /// The plugin the environment body runs.
    pub plugin: &'a Path,
    /// The directory the script runs in.
    pub cwd: &'a Path,
    /// The file this environment's body is being written to.
    pub script_file: &'a Path,
    /// The body itself, for a command that carries it to another machine.
    pub script_text: &'a str,
    /// The item arguments.
    pub args: &'a [String],
    /// The interpreter, as a word: a name, or the login shell with `-l`.
    pub shebang: &'a str,
    /// The interpreter resolved on `PATH` or in `dirs`, else the same name.
    pub shebang_abs: &'a str,
    /// The script's first line without `#!`.
    pub shebang_raw: &'a str,
    /// The script's own text, for an environment that has to hand the script
    /// itself somewhere: a remote shell, reached over `{script_text}`.
    pub script_body: &'a str,
    /// The environment's `path` directories, prepended to the child's `PATH`.
    pub dirs: &'a [PathBuf],
    /// The rendered environment line. Presentation only.
    pub run: &'a str,
}

/// Every placeholder `context` accepts, for an error message.
fn supported(context: Context) -> Vec<&'static str> {
    match context {
        Context::Command | Context::PresentationCommand => COMMAND_NAMES.to_vec(),
        Context::Body => BODY_NAMES.to_vec(),
        Context::PresentationScript => PRESENTATION_SCRIPT_NAMES.to_vec(),
    }
}

/// A placeholder split into its name and modifiers, checked against `context`.
fn check_token(token: &str, context: Context) -> Result<(&str, bool, bool), LaunchError> {
    let mut parts = token.split(':');
    let name = parts.next().unwrap_or_default();
    let (mut raw, mut slash) = (false, false);
    for modifier in parts {
        match modifier {
            "raw" => raw = true,
            "slash" => slash = true,
            other => {
                return Err(LaunchError::Template(format!(
                    "unknown modifier :{other} in {{{token}}}"
                )))
            }
        }
    }
    let names = supported(context);
    if !names.contains(&name) {
        return Err(match migration_hint(name, context) {
            Some(hint) => LaunchError::Template(format!(
                "{{{name}}} is no longer a placeholder here: {hint}"
            )),
            None => LaunchError::Template(format!(
                "unknown placeholder {{{name}}}; supported here: {}",
                names.join(", ")
            )),
        });
    }
    if slash && !PATH_NAMES.contains(&name) {
        return Err(LaunchError::Template(format!(
            ":slash converts a path, and {{{name}}} is not one"
        )));
    }
    Ok((name, raw, slash))
}

/// Replace every placeholder in `text`, leaving `${…}` alone because that is
/// shell text, not ours.
fn map_placeholders(
    text: &str,
    mut render: impl FnMut(&str) -> Result<String, LaunchError>,
) -> Result<String, LaunchError> {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    loop {
        let Some(at) = rest.find('{') else {
            out.push_str(rest);
            return Ok(out);
        };
        if at > 0 && rest.as_bytes()[at - 1] == b'$' {
            out.push_str(&rest[..=at]);
            rest = &rest[at + 1..];
            continue;
        }
        out.push_str(&rest[..at]);
        let after = &rest[at + 1..];
        let Some(end) = after.find('}') else {
            return Err(LaunchError::Template(format!(
                "unterminated placeholder in {text:?}"
            )));
        };
        out.push_str(&render(&after[..end])?);
        rest = &after[end + 1..];
    }
}

/// Check a template without rendering it: unknown names, unknown modifiers and
/// placeholders used in the wrong layer are reported by name.
pub fn validate_in(text: &str, context: Context) -> Result<(), LaunchError> {
    map_placeholders(text, |token| {
        check_token(token, context)?;
        Ok(String::new())
    })
    .map(|_| ())
}

/// Render `text` for `values`.
pub fn substitute(
    text: &str,
    values: &Values,
    quoting: Quoting,
    context: Context,
) -> Result<String, LaunchError> {
    map_placeholders(text, |token| insert(token, values, quoting, context))
}

fn insert(
    token: &str,
    values: &Values,
    quoting: Quoting,
    context: Context,
) -> Result<String, LaunchError> {
    let (name, raw, slash) = check_token(token, context)?;
    // A shebang is a code fragment: a name from the script's own first line,
    // checked to be a plain word, so it needs no quoting layer.
    if name == "shebang" {
        return Ok(values.shebang.to_string());
    }
    if name == "shebang_raw" {
        return Ok(values.shebang_raw.to_string());
    }
    // Script text, not a value: it is inserted as written and never quoted.
    if name == "script_body" {
        return Ok(values.script_body.to_string());
    }
    // The body is a program, not a value: it is one quoted word.
    if name == "script_text" {
        return Ok(if raw {
            values.script_text.to_string()
        } else {
            quote_line(values.script_text, quoting)
        });
    }
    if name == "args" {
        if raw {
            return Ok(values.args.join(" "));
        }
        let words: Vec<String> = values.args.iter().map(|arg| quote(arg, quoting)).collect();
        return Ok(words.join(" "));
    }
    // `command` and `run` are command lines already, so a shell quotes them as
    // one word while AppleScript, a batch file and an argv entry take them as
    // written.
    let text = match name {
        "command" => command_line(values),
        "run" => values.run.to_string(),
        other => plain_value(other, values, slash),
    };
    if raw {
        return Ok(text);
    }
    Ok(match name {
        "command" | "run" => quote_line(&text, quoting),
        _ => quote(&text, quoting),
    })
}

fn plain_value(name: &str, values: &Values, slash: bool) -> String {
    let path = |value: &Path| separator_fix(value, slash);
    let parent = |value: &Path| separator_fix(value.parent().unwrap_or(value), slash);
    let name_of = |value: &Path| {
        value
            .file_name()
            .map(|name| name.to_string_lossy().into_owned())
            .unwrap_or_default()
    };
    match name {
        // A command names the body file this process wrote.
        "script" => path(values.script_file),
        "script_dir" => parent(values.script_file),
        "script_name" => name_of(values.script_file),
        "script_posix" => posix_path(values.script_file),
        // A body names the plugin it runs.
        "plugin" => path(values.plugin),
        "plugin_dir" => parent(values.plugin),
        "plugin_name" => name_of(values.plugin),
        // The plugin's path inside the directory a body's `{cwd}` is mounted
        // at, which is how a container reaches a plugin: the host's absolute
        // path does not exist there.
        "plugin_rel" => match values.plugin.strip_prefix(values.cwd) {
            Ok(rel) if !rel.as_os_str().is_empty() => separator_fix(rel, slash),
            _ => name_of(values.plugin),
        },
        "plugin_posix" => posix_path(values.plugin),
        "cwd" => path(values.cwd),
        "cwd_posix" => posix_path(values.cwd),
        "path" => values
            .dirs
            .iter()
            .map(|dir| separator_fix(dir, slash))
            .collect::<Vec<_>>()
            .join(":"),
        _ => values.shebang_abs.to_string(),
    }
}

/// A path with `\` written as `/` when asked, so a tool that rejects Windows
/// separators (Docker's volume arguments) still gets a usable path.
fn separator_fix(value: &Path, slash: bool) -> String {
    let text = value.to_string_lossy();
    if slash {
        text.replace('\\', "/")
    } else {
        text.into_owned()
    }
}

/// The same path as a WSL2 distro sees it: `C:\a\b` is `/mnt/c/a/b`.
pub fn posix_path(value: &Path) -> String {
    let text = value.to_string_lossy();
    let bytes = text.as_bytes();
    if bytes.len() >= 3
        && bytes[0].is_ascii_alphabetic()
        && bytes[1] == b':'
        && (bytes[2] == b'\\' || bytes[2] == b'/')
    {
        let drive = (bytes[0] as char).to_ascii_lowercase();
        return format!("/mnt/{drive}/{}", text[3..].replace('\\', "/"));
    }
    text.replace('\\', "/")
}

/// The script's first line without `#!`, when it is a shebang.
pub fn shebang_of(script: &Path) -> Option<String> {
    use std::io::Read;
    let mut buffer = [0u8; SHEBANG_CAP];
    let mut file = std::fs::File::open(script).ok()?;
    let read = file.read(&mut buffer).ok()?;
    let text = String::from_utf8_lossy(&buffer[..read]);
    let line = text.lines().next()?.trim_start();
    line.strip_prefix("#!").map(|rest| rest.trim().to_string())
}

/// A script's own text, up to [`SCRIPT_BODY_CAP`] bytes.
///
/// Used only by a body that embeds the script (`{script_body}`), which is how a
/// remote shell receives a script it cannot read from this filesystem.
fn read_script(script: &Path) -> Result<String, LaunchError> {
    use std::io::Read;
    let file = std::fs::File::open(script).map_err(|source| LaunchError::ScriptBody {
        path: script.to_path_buf(),
        source,
    })?;
    let mut bytes = Vec::new();
    file.take(SCRIPT_BODY_CAP as u64)
        .read_to_end(&mut bytes)
        .map_err(|source| LaunchError::ScriptBody {
            path: script.to_path_buf(),
            source,
        })?;
    Ok(String::from_utf8_lossy(&bytes).into_owned())
}

/// The interpreter a shebang names, as a plain word.
///
/// `#!/usr/bin/env python3` and `#!/bin/sh -e` both reduce to a name; a line
/// that names something other than a plain word is refused, because the name is
/// written into a shell command unquoted.
pub fn interpreter_of(shebang: &str) -> Option<String> {
    let mut words = shebang.split_whitespace();
    let first = words.next()?;
    let program = if Path::new(first).file_name()? == "env" {
        words
            .find(|word| !word.starts_with('-') && !word.contains('='))?
            .to_string()
    } else {
        first.to_string()
    };
    let name = Path::new(&program)
        .file_name()?
        .to_string_lossy()
        .into_owned();
    is_interpreter_name(&name).then_some(name)
}

fn is_interpreter_name(name: &str) -> bool {
    !name.is_empty()
        && name
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || "._+-".contains(c))
}

/// The login shell a plugin that asks to run in bash gets, as a word.
///
/// It keeps `-l` for the shells that open their profile that way: a tray
/// started by the desktop has a minimal `PATH`, and the profile is where the
/// user's own `PATH` comes from.
pub fn login_shell() -> String {
    #[cfg(windows)]
    {
        "bash -l".to_string()
    }
    #[cfg(not(windows))]
    {
        let name = std::env::var("SHELL")
            .ok()
            .filter(|shell| !shell.is_empty())
            .and_then(|shell| {
                Path::new(&shell)
                    .file_name()
                    .map(|name| name.to_string_lossy().into_owned())
            })
            .filter(|name| is_interpreter_name(name))
            .unwrap_or_else(|| "sh".to_string());
        if matches!(
            name.as_str(),
            "bash" | "zsh" | "fish" | "sh" | "dash" | "ksh"
        ) {
            format!("{name} -l")
        } else {
            name
        }
    }
}

/// `{shebang} {plugin} {args}`, the command the default environment body runs.
pub fn command_line(values: &Values) -> String {
    let mut words = vec![
        values.shebang.to_string(),
        crate::runner::shell_quote(&values.plugin.to_string_lossy()),
    ];
    words.extend(
        values
            .args
            .iter()
            .map(|arg| crate::runner::shell_quote(arg)),
    );
    words.join(" ")
}

fn quote(value: &str, quoting: Quoting) -> String {
    match quoting {
        Quoting::Shell => crate::runner::shell_quote(value),
        Quoting::AppleScript => applescript_literal(value),
        Quoting::Cmd => cmd_quote(value),
        Quoting::Argv => value.to_string(),
    }
}

fn quote_line(text: &str, quoting: Quoting) -> String {
    match quoting {
        Quoting::Shell => crate::runner::shell_quote(text),
        Quoting::AppleScript => applescript_literal(text),
        Quoting::Cmd | Quoting::Argv => text.to_string(),
    }
}

fn applescript_literal(text: &str) -> String {
    format!("\"{}\"", text.replace('\\', "\\\\").replace('"', "\\\""))
}

/// One `cmd.exe` argument. Only the characters that mean nothing special to
/// `cmd` are left bare.
fn cmd_quote(value: &str) -> String {
    if !value.is_empty()
        && value
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || "._-/:\\+=".contains(c))
    {
        return value.to_string();
    }
    // `cmd.exe` has no escape for a quote inside a quoted argument: the doubled
    // form is what a batch file needs, and it is also what a caller cannot rely
    // on when the line is handed to `cmd /C`. A value that contains one is
    // refused by the template check rather than mangled here.
    format!("\"{}\"", value.replace('"', "\"\""))
}

/// The candidates of a `;`-separated command list, trimmed and non-empty.
pub fn split_command(list: &str) -> Vec<&str> {
    list.split(';')
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .collect()
}

/// One command template as argv, honouring single and double quotes. There is
/// no escape processing: a Windows path keeps its backslashes.
pub fn parse_argv(template: &str) -> Result<Vec<String>, LaunchError> {
    let mut argv = Vec::new();
    let mut current = String::new();
    let mut quoted_word = false;
    let mut chars = template.chars();
    while let Some(c) = chars.next() {
        match c {
            '\'' | '"' => {
                quoted_word = true;
                let mut closed = false;
                for inner in chars.by_ref() {
                    if inner == c {
                        closed = true;
                        break;
                    }
                    current.push(inner);
                }
                if !closed {
                    return Err(LaunchError::Template(format!(
                        "unbalanced {c} in {template:?}"
                    )));
                }
            }
            c if c.is_whitespace() => {
                if quoted_word || !current.is_empty() {
                    argv.push(std::mem::take(&mut current));
                    quoted_word = false;
                }
            }
            c => current.push(c),
        }
    }
    if quoted_word || !current.is_empty() {
        argv.push(current);
    }
    Ok(argv)
}

/// Resolve a program the way the platform's loader would: an absolute or
/// separator-bearing name is a path, a bare name is looked for in `dirs`
/// (with `PATHEXT` on Windows) and then on `PATH`.
pub fn find_program(name: &str, dirs: &[PathBuf]) -> Option<PathBuf> {
    let direct = Path::new(name);
    if direct.is_absolute() || name.contains('/') || name.contains('\\') {
        return direct.is_file().then(|| direct.to_path_buf());
    }
    for dir in dirs {
        let candidate = dir.join(name);
        if candidate.is_file() {
            return Some(candidate);
        }
        for extension in program_extensions() {
            let candidate = dir.join(format!("{name}{extension}"));
            if candidate.is_file() {
                return Some(candidate);
            }
        }
    }
    on_path(name)
}

fn program_extensions() -> Vec<String> {
    #[cfg(windows)]
    {
        std::env::var("PATHEXT")
            .unwrap_or_else(|_| ".EXE;.CMD;.BAT;.COM".into())
            .split(';')
            .filter(|extension| !extension.is_empty())
            .map(str::to_string)
            .collect()
    }
    #[cfg(not(windows))]
    {
        Vec::new()
    }
}

fn on_path(name: &str) -> Option<PathBuf> {
    #[cfg(windows)]
    {
        crate::platform::find_executable(name)
    }
    #[cfg(not(windows))]
    {
        let path = std::env::var_os("PATH")?;
        std::env::split_paths(&path)
            .map(|dir| dir.join(name))
            .find(|candidate| candidate.is_file())
    }
}

/// Prepend `dirs` to a child's `PATH`: the Unix tools a script assumes, without
/// those directories in the tray's own environment.
pub fn with_environment_path(command: &mut Command, dirs: &[PathBuf]) {
    if dirs.is_empty() {
        return;
    }
    let mut parts: Vec<PathBuf> = dirs.to_vec();
    if let Some(existing) = std::env::var_os("PATH") {
        parts.extend(std::env::split_paths(&existing));
    }
    if let Ok(joined) = std::env::join_paths(parts) {
        command.env("PATH", joined);
    }
}

/// Directory launchers are written to, under `base` when the caller names one
/// (tests do, so a sandbox never needs the user's cache directory).
pub fn launcher_dir(base: Option<&Path>) -> PathBuf {
    base.map(Path::to_path_buf)
        .or_else(dirs::cache_dir)
        .unwrap_or_else(|| PathBuf::from("."))
        .join("trayscripter")
        .join("run")
}

static LAUNCHER_COUNTER: AtomicU64 = AtomicU64::new(0);

/// A path for a new launcher. One per spawn: `{args}` varies per activation, so
/// a launcher cannot be reused.
pub fn launcher_path(dir: &Path, language: Language) -> PathBuf {
    let stamp = SystemTime::now()
        .duration_since(SystemTime::UNIX_EPOCH)
        .map(|elapsed| elapsed.as_nanos())
        .unwrap_or(0);
    let counter = LAUNCHER_COUNTER.fetch_add(1, Ordering::Relaxed);
    dir.join(format!(
        "run-{}-{stamp}-{counter}.{}",
        std::process::id(),
        language.extension()
    ))
}

/// Write a launcher body, owned and executable by this user only.
pub fn write_launcher(path: &Path, body: &str) -> Result<(), LaunchError> {
    let parent = path.parent().unwrap_or(Path::new("."));
    crate::fsutil::create_private_dir(parent)
        .map_err(|e| LaunchError::BodyFile(format!("cannot create {}: {e}", parent.display())))?;
    prune_launchers(parent);
    crate::fsutil::write_private_executable(path, body.as_bytes())
        .map_err(|e| LaunchError::BodyFile(format!("cannot write {}: {e}", path.display())))
}

/// Delete launchers a crashed run left behind. A per-file error is logged and
/// does not stop the write.
fn prune_launchers(dir: &Path) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    let now = SystemTime::now();
    for entry in entries.flatten() {
        // Only this app's launchers: a file someone else keeps in the directory
        // is not stale because it is old.
        if !entry.file_name().to_string_lossy().starts_with("run-") {
            continue;
        }
        let Ok(modified) = entry.metadata().and_then(|meta| meta.modified()) else {
            continue;
        };
        let stale = now
            .duration_since(modified)
            .map(|age| age > LAUNCHER_MAX_AGE)
            .unwrap_or(false);
        if !stale {
            continue;
        }
        if let Err(e) = std::fs::remove_file(entry.path()) {
            log::debug!(
                "cannot remove stale launcher {}: {e}",
                entry.path().display()
            );
        }
    }
}

/// The environment layer for one launch.
pub struct Environment<'a> {
    /// The body, a template: the environment's `script`.
    pub template: &'a str,
    /// `;`-separated argv templates, tried in order: the environment's
    /// `command`.
    pub command: &'a str,
    /// The plugin the body runs.
    pub plugin: &'a Path,
    /// Its working directory.
    pub cwd: &'a Path,
    /// Its arguments.
    pub args: &'a [String],
    /// Directories prepended to its `PATH`.
    pub dirs: &'a [PathBuf],
    /// Run the login shell instead of the script's interpreter.
    pub login: bool,
}

/// A child command, and the body file it was written from.
pub struct Prepared {
    pub command: Command,
}

/// How long an `ETXTBSY` from a just-written launcher is retried for.
///
/// The kernel clears the answer as soon as the other process execs, which is
/// microseconds; the budget is generous because a loaded machine may not get
/// around to that process for a while, and a shorter one turned a busy launcher
/// into a failed run there.
const SPAWN_RETRY: Duration = Duration::from_secs(1);
/// How long one retry waits before it tries the exec again.
const SPAWN_BACKOFF: Duration = Duration::from_millis(5);

/// Spawn a command that runs a launcher this process has just written.
///
/// The write descriptor is closed before the exec, but a `fork` in another
/// thread — a plugin run, an action, a menu window — can still hold a copy of it
/// for the moments until that child's own `exec`, and while another process
/// holds the file open for writing the kernel answers `execve` with `ETXTBSY`
/// (Linux refuses while this process holds it too; macOS does not). Retrying is
/// the remedy: the copy goes away as soon as the other child execs.
pub fn spawn_launcher(
    spec: &mut crate::process::ProcessSpec,
) -> Result<crate::process::Running, crate::process::ProcessError> {
    retry_while_busy(|| spec.spawn())
}

/// Run `spawn` until it stops answering `ETXTBSY`, or until `SPAWN_RETRY` has
/// passed, and answer the last error then.
///
/// The loop takes the spawn as a closure so a test can drive it with the exact
/// error the kernel produces without needing a kernel that produces it: Linux
/// refuses an exec of a file open for writing by *any* process, while macOS
/// refuses it only when another process holds the write descriptor, so a test
/// that holds one in its own process proves nothing there.
fn retry_while_busy(
    mut spawn: impl FnMut() -> Result<crate::process::Running, crate::process::ProcessError>,
) -> Result<crate::process::Running, crate::process::ProcessError> {
    let started = std::time::Instant::now();
    loop {
        match spawn() {
            Err(crate::process::ProcessError::Spawn(e))
                if e.kind() == std::io::ErrorKind::ExecutableFileBusy
                    && started.elapsed() < SPAWN_RETRY =>
            {
                std::thread::sleep(SPAWN_BACKOFF);
            }
            other => return other,
        }
    }
}

/// What a launcher body is rendered from, with everything owned that the
/// template may name.
#[derive(Clone)]
struct Rendered<'a> {
    plugin: &'a Path,
    body: String,
    cwd: &'a Path,
    args: &'a [String],
    dirs: &'a [PathBuf],
    launcher: PathBuf,
    shebang: String,
    shebang_abs: String,
    shebang_raw: String,
    script_body: String,
    run: String,
}

impl Rendered<'_> {
    fn values(&self) -> Values<'_> {
        Values {
            plugin: self.plugin,
            cwd: self.cwd,
            script_file: &self.launcher,
            script_text: &self.body,
            args: self.args,
            shebang: &self.shebang,
            shebang_abs: &self.shebang_abs,
            shebang_raw: &self.shebang_raw,
            script_body: &self.script_body,
            dirs: self.dirs,
            run: &self.run,
        }
    }
}

/// Whether a command template names the body file: `{script}` and its path
/// forms, but not `{script_text}`, which carries the body itself.
fn names_the_body_file(template: &str) -> bool {
    let mut rest = template;
    while let Some(start) = rest.find('{') {
        rest = &rest[start + 1..];
        let end = rest.find(['}', ':']).unwrap_or(rest.len());
        if matches!(
            &rest[..end],
            "script" | "script_dir" | "script_name" | "script_posix"
        ) {
            return true;
        }
        rest = &rest[end..];
    }
    false
}

impl Environment<'_> {
    fn rendered(&self, dir: &Path, language: Language) -> Result<Rendered<'_>, LaunchError> {
        // A script removed between discovery and this run is a clear failure,
        // not a shell's "cannot open" three layers down.
        if !self.plugin.is_file() {
            return Err(LaunchError::ScriptMissing(self.plugin.to_path_buf()));
        }
        let raw = shebang_of(self.plugin).unwrap_or_default();
        let shebang = if self.login {
            login_shell()
        } else {
            interpreter_of(&raw).unwrap_or_else(|| "sh".to_string())
        };
        let absolute = find_program(
            shebang.split_whitespace().next().unwrap_or(&shebang),
            self.dirs,
        )
        .map(|path| path.to_string_lossy().into_owned())
        .unwrap_or_else(|| shebang.clone());
        // The entry is read only for a body that embeds it: the usual body
        // names a path, and a plugin script is not worth holding in memory
        // twice on every refresh.
        let script_body = if self.template.contains("{script_body") {
            read_script(self.plugin)?
        } else {
            String::new()
        };
        Ok(Rendered {
            plugin: self.plugin,
            body: String::new(),
            cwd: self.cwd,
            args: self.args,
            dirs: self.dirs,
            launcher: launcher_path(dir, language),
            shebang,
            shebang_abs: absolute,
            shebang_raw: raw,
            script_body,
            run: String::new(),
        })
    }

    /// Render the body around `script` and write it as a launcher.
    /// Render the body an environment runs, and name the launcher it would be
    /// written to. The file itself is written by [`Environment::prepare`] and
    /// only when a template names it.
    fn render_body(&self, dir: &Path) -> Result<(Rendered<'_>, String), LaunchError> {
        let mut rendered = self.rendered(dir, Language::Shell)?;
        let body = substitute(
            self.template,
            &rendered.values(),
            Quoting::Shell,
            Context::Body,
        )?;
        // A command may carry the body itself (`{script_text}`), so the render
        // is part of what later placeholders see.
        rendered.body = body.clone();
        Ok((rendered, body))
    }

    /// The headless command: the first candidate of the environment command
    /// that resolves, or the body file itself when the command is empty.
    ///
    /// The body file is written only when the command names it (`{script}` and
    /// its path forms) or when there is no command at all. A command that runs
    /// something else must prepare without a writable directory — a sandboxed
    /// build and a user whose cache directory is read-only both have none.
    pub fn prepare(&self, dir: &Path) -> Result<Prepared, LaunchError> {
        let (rendered, body) = self.render_body(dir)?;
        let candidates = split_command(self.command);
        if candidates.is_empty() || names_the_body_file(self.command) {
            write_launcher(&rendered.launcher, &body)?;
        }
        let values = rendered.values();
        if candidates.is_empty() {
            let mut command = Command::new(&rendered.launcher);
            with_environment_path(&mut command, self.dirs);
            return Ok(Prepared { command });
        }
        for candidate in candidates {
            let tokens = match parse_argv(candidate) {
                Ok(tokens) => tokens,
                Err(e) => {
                    log::debug!("environment command {candidate:?}: {e}; skipped");
                    continue;
                }
            };
            let mut argv: Vec<String> = Vec::new();
            for token in tokens {
                if token == "{args}" {
                    argv.extend(self.args.iter().cloned());
                } else {
                    argv.push(substitute(
                        &token,
                        &values,
                        Quoting::Argv,
                        Context::Command,
                    )?);
                }
            }
            let Some(program) = argv.first() else {
                continue;
            };
            let Some(path) = find_program(program, self.dirs) else {
                log::debug!("environment command {candidate:?}: {program} is not here; skipped");
                continue;
            };
            let mut command = Command::new(&path);
            command.args(&argv[1..]);
            with_environment_path(&mut command, self.dirs);
            crate::platform::hide_console(&mut command);
            log::debug!(
                "environment: {} via {}",
                rendered.plugin.display(),
                path.display()
            );
            return Ok(Prepared { command });
        }
        Err(LaunchError::NoCandidate(self.command.to_string()))
    }

    /// Write both launchers — environment inside presentation — and return the
    /// line the host runs to open the window.
    #[allow(clippy::too_many_arguments)]
    pub fn presentation(
        &self,
        dir: &Path,
        command: &str,
        body: &str,
        body_language: Language,
        quoting: Quoting,
        run_quoting: Quoting,
    ) -> Result<String, LaunchError> {
        let (rendered, environment_body) = self.render_body(dir)?;
        write_launcher(&rendered.launcher, &environment_body)?;
        let run = environment_line(self.command, &rendered.values(), run_quoting)?;
        let mut outer = rendered;
        outer.run = run;
        outer.launcher = launcher_path(dir, body_language);
        let text = substitute(body, &outer.values(), quoting, Context::PresentationScript)?;
        write_launcher(&outer.launcher, &text)?;
        substitute(
            command,
            &outer.values(),
            quoting,
            Context::PresentationCommand,
        )
    }
}

/// The environment command as one line, for a window to type: the candidates
/// joined with `||` so the shell inside the window does the fallback, and one
/// AppleScript literal when the caller is an AppleScript body.
pub fn environment_line(
    command: &str,
    values: &Values,
    quoting: Quoting,
) -> Result<String, LaunchError> {
    // The line is read by the reader the caller names, so each substituted value
    // is quoted for that reader: a batch body is parsed by `cmd.exe` before bash
    // ever sees the line, and a value quoted with single quotes carries
    // `&`/`^`/`%` straight into cmd. AppleScript wraps the whole line, so its
    // inner quoting is the shell's.
    let inner = match quoting {
        Quoting::Cmd => Quoting::Cmd,
        Quoting::Shell | Quoting::AppleScript | Quoting::Argv => Quoting::Shell,
    };
    let candidates = split_command(command);
    let line = if candidates.is_empty() {
        quote(&values.script_file.to_string_lossy(), inner)
    } else {
        let mut parts = Vec::with_capacity(candidates.len());
        for candidate in candidates {
            parts.push(substitute(candidate, values, inner, Context::Command)?);
        }
        parts.join(" || ")
    };
    // `||` is the same "or" in both readers: shell and `cmd.exe`.
    Ok(match quoting {
        Quoting::AppleScript => applescript_literal(&line),
        Quoting::Shell | Quoting::Cmd | Quoting::Argv => line,
    })
}

#[cfg(test)]
mod error_tests {
    use super::{Environment, LaunchError};
    use std::path::Path;

    fn environment<'a>(plugin: &'a Path, command: &'a str) -> Environment<'a> {
        Environment {
            template: "#!/bin/sh\nexec {shebang} {plugin}\n",
            command,
            plugin,
            cwd: Path::new("/tmp"),
            args: &[],
            dirs: &[],
            login: false,
        }
    }

    /// The variants are what a caller acts on; the sentences are what the log
    /// shows, and they are unchanged.
    #[test]
    fn a_launch_failure_names_its_cause() {
        let missing = LaunchError::ScriptMissing(std::path::PathBuf::from("/p/a.sh"));
        assert_eq!(
            missing.to_string(),
            "cannot start plugin: /p/a.sh is not there"
        );
        assert_eq!(
            LaunchError::NoCandidate("sh {script}".to_string()).to_string(),
            "no environment command from \"sh {script}\" could be started; set the environment's command or path"
        );
        assert_eq!(
            LaunchError::BodyFile("cannot write /l/x.sh: denied".to_string()).to_string(),
            "cannot write /l.sh: denied".replace("/l.sh", "/l/x.sh")
        );
        assert_eq!(
            LaunchError::ScriptBody {
                path: std::path::PathBuf::from("/p/a.sh"),
                source: std::io::Error::new(std::io::ErrorKind::PermissionDenied, "denied"),
            }
            .to_string(),
            "cannot read /p/a.sh: denied"
        );
    }

    /// A plugin whose file vanished between discovery and the run, and a
    /// command none of whose candidates resolve, are different variants with
    /// the same sentences as before.
    #[test]
    fn prepare_reports_a_missing_plugin_and_an_unstartable_command() {
        let gone = environment(Path::new("/definitely/not/here.sh"), "sh {script}");
        let error = gone
            .prepare(Path::new("/tmp/body-a"))
            .err()
            .expect("the plugin is not there");
        assert!(matches!(error, LaunchError::ScriptMissing(_)), "{error:?}");

        let root = std::env::temp_dir().join(format!(
            "trayscripter-launch-error-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|elapsed| elapsed.as_nanos())
                .unwrap_or(0)
        ));
        std::fs::create_dir_all(&root).unwrap();
        let plugin = root.join("p.sh");
        std::fs::write(&plugin, "#!/bin/sh\nexit 0\n").unwrap();
        let unstartable = environment(&plugin, "definitely-not-a-shell {script}");
        let error = unstartable
            .prepare(&root.join("body-b"))
            .err()
            .expect("no candidate resolves");
        assert!(matches!(error, LaunchError::NoCandidate(_)), "{error:?}");
        // The body file is written even when no candidate resolves: the file is
        // the transport, and its failure would be the more useful message.
        assert!(std::fs::read_dir(root.join("body-b")).unwrap().count() > 0);
        let _ = std::fs::remove_dir_all(&root);
    }
}

#[cfg(all(test, unix))]
mod tests {
    use super::{cmd_quote, retry_while_busy, spawn_launcher, SPAWN_RETRY};
    use crate::process::{ProcessError, ProcessSpec};
    use std::io::ErrorKind;
    use std::process::{Command, Stdio};
    use std::time::{Duration, Instant};

    /// `cmd.exe` has no escape for a quote inside a quoted argument; the
    /// doubled form is what a batch file needs, and the value is quoted whether
    /// or not it needed to be.
    #[test]
    fn a_quote_is_doubled_inside_the_argument() {
        assert_eq!(cmd_quote(r#"a"b"#), r#""a""b""#);
        assert_eq!(cmd_quote("plain"), "plain");
        assert_eq!(cmd_quote("two words"), "\"two words\"");
    }

    /// A launcher written for one run: executable, and meant to be executed
    /// while something else holds it open for writing.
    fn launcher(label: &str) -> (std::path::PathBuf, std::path::PathBuf) {
        let dir = std::env::temp_dir().join(format!(
            "trayscripter-exec-{label}-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|elapsed| elapsed.as_nanos())
                .unwrap_or(0)
        ));
        std::fs::create_dir_all(&dir).unwrap();
        let script = dir.join("run-1.sh");
        std::fs::write(&script, "#!/bin/sh\nexit 0\n").unwrap();
        {
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(&script, std::fs::Permissions::from_mode(0o700)).unwrap();
        }
        (script, dir)
    }

    /// A process that holds `script` open for writing until its stdin closes,
    /// and the handle that closes it.
    ///
    /// The holder is a process of its own because that is the case the retry
    /// exists for, and the only one every kernel reports: a write descriptor in
    /// the spawning process itself leaves the exec succeeding on macOS.
    fn hold_open(script: &std::path::Path) -> (std::process::Child, std::process::ChildStdin) {
        let mut holder = Command::new("sh")
            .arg("-c")
            // `>>` and not `>`: appending keeps the launcher's bytes, while a
            // truncating open would leave an empty file to exec.
            .arg("exec 3>>\"$1\" || exit 1; cat >/dev/null")
            .arg("sh")
            .arg(script)
            .stdin(Stdio::piped())
            .spawn()
            .expect("a shell to hold the launcher open");
        let stdin = holder.stdin.take().expect("the holder's stdin");
        (holder, stdin)
    }

    /// Whether the kernel refuses an exec of `script` because a process holds it
    /// open for writing: the premise, asked rather than assumed, and asked
    /// repeatedly until the holder has taken the file (a shell needs a moment to
    /// start, and a fixed sleep would call slow starts "not busy").
    fn held_open(script: &std::path::Path) -> bool {
        let deadline = Instant::now() + Duration::from_secs(2);
        while Instant::now() < deadline {
            match Command::new(script).spawn() {
                Ok(mut child) => {
                    let _ = child.wait();
                    std::thread::sleep(Duration::from_millis(5));
                }
                Err(e) if e.kind() == ErrorKind::ExecutableFileBusy => return true,
                Err(e) => panic!("the launcher cannot run at all: {e}"),
            }
        }
        false
    }

    /// The race this helper exists for: a launcher is written and executed at
    /// once, and another process's `fork` still holds the write descriptor for
    /// the moments before its own `exec`. The first attempts are refused and the
    /// exec goes through as soon as the handle is gone.
    ///
    /// The kernel is probed first instead of assumed: a kernel that does not
    /// report `ETXTBSY` for a file another process holds open has nothing to
    /// retry, and the retry itself is covered by the synthetic test below.
    #[test]
    fn a_launcher_held_by_another_process_is_retried() {
        let (script, dir) = launcher("held");
        let (mut holder, stdin) = hold_open(&script);
        if !held_open(&script) {
            eprintln!(
                "this kernel does not report ExecutableFileBusy for a launcher another process holds open for writing; the retry is covered by a_busy_launcher_is_retried_until_it_runs"
            );
            drop(stdin);
            let _ = holder.wait();
            let _ = std::fs::remove_dir_all(&dir);
            return;
        }
        // Released while the retry is running, so the spawn has to wait for the
        // holder rather than fail once and give up.
        let releaser = std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(15));
            drop(stdin);
        });
        let mut spec = ProcessSpec::new(Command::new(&script), std::env::temp_dir());
        let child = spawn_launcher(&mut spec).expect("the launcher runs");
        assert!(child.wait_timeout(&never()).success());
        releaser.join().unwrap();
        let _ = holder.wait();
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// A busy answer is retried, and the run that finally works is the one
    /// reported: this is the retry itself, without a kernel to produce the
    /// error.
    #[test]
    fn a_busy_launcher_is_retried_until_it_runs() {
        let attempts = std::cell::Cell::new(0);
        let mut spec = ProcessSpec::new(Command::new("true"), std::env::temp_dir());
        let child = retry_while_busy(|| {
            attempts.set(attempts.get() + 1);
            if attempts.get() < 3 {
                return Err(ProcessError::Spawn(std::io::Error::from(
                    ErrorKind::ExecutableFileBusy,
                )));
            }
            spec.spawn()
        })
        .expect("the third attempt runs");
        assert!(child.wait_timeout(&never()).success());
        assert_eq!(attempts.get(), 3);
    }

    /// A file that stays busy is reported to the caller: the retry is bounded,
    /// and a real failure must not become a hang.
    #[test]
    fn a_launcher_that_stays_busy_is_reported() {
        let started = Instant::now();
        let attempts = std::cell::Cell::new(0);
        let error = retry_while_busy(|| {
            attempts.set(attempts.get() + 1);
            Err(ProcessError::Spawn(std::io::Error::from(
                ErrorKind::ExecutableFileBusy,
            )))
        })
        .unwrap_err();
        let ProcessError::Spawn(error) = error else {
            panic!("a busy launcher is a spawn error");
        };
        assert_eq!(error.kind(), ErrorKind::ExecutableFileBusy);
        assert!(
            started.elapsed() >= SPAWN_RETRY,
            "it gave up after {:?}",
            started.elapsed()
        );
        assert!(attempts.get() > 1, "it tried {} times", attempts.get());
    }

    /// A flag no run sets: these tests wait for children that must finish.
    fn never() -> std::sync::atomic::AtomicBool {
        std::sync::atomic::AtomicBool::new(false)
    }
}

/// What a Windows presentation line does when `cmd.exe` is its reader.
///
/// On Windows the batch body is parsed by `cmd.exe` before any interpreter sees
/// it, so a value quoted for a POSIX shell is not one argument: `<`, `>`, `&`
/// and `|` split the line and the rest runs as a second command. These tests run
/// `cmd` itself, which is why they exist only on Windows.
#[cfg(all(test, windows))]
mod cmd_line_tests {
    use super::{environment_line, Quoting, Values};
    use std::path::{Path, PathBuf};

    fn values<'a>(script_file: &'a Path) -> Values<'a> {
        Values {
            plugin: Path::new(r"C:\plugins\weather.1m.sh"),
            cwd: Path::new(r"C:\plugins"),
            script_file,
            script_text: "echo hi\n",
            args: &[],
            shebang: "bash",
            shebang_abs: r"C:\msys64\usr\bin\bash.exe",
            shebang_raw: "#!/bin/bash",
            script_body: "echo hi\n",
            dirs: &[],
            run: "",
        }
    }

    /// `cmd` prints the whole path, so the `&` did not start a second command.
    #[test]
    fn a_metacharacter_in_a_path_does_not_split_the_line() {
        let script = Path::new(r"C:\l\a&b\run 1.cmd");
        let line = environment_line("cmd /c echo {script}", &values(script), Quoting::Cmd)
            .expect("a rendered line");
        assert!(line.contains('"'), "quoted for cmd: {line}");
        assert!(!line.contains('\''), "not quoted for a POSIX shell: {line}");

        let output = std::process::Command::new("cmd")
            .args(["/c", &line])
            .output()
            .expect("cmd runs on Windows");
        let stdout = String::from_utf8_lossy(&output.stdout);
        assert!(
            stdout.contains("run 1.cmd"),
            "the whole value reached the command: {stdout}"
        );
    }

    /// A `>` in a path redirects output unless the value is quoted: the file
    /// below would be written by the redirection, not by the program.
    #[test]
    fn a_redirect_in_a_path_does_not_create_a_file() {
        let dir = std::env::temp_dir().join(format!("trayscripter-cmd-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("a temporary directory");
        // `>` in the file *name*: unquoted, cmd would write a file elsewhere.
        let script = dir.join("a>b.cmd");
        let line = environment_line("cmd /c echo {script}", &values(&script), Quoting::Cmd)
            .expect("a rendered line");
        let _ = std::process::Command::new("cmd")
            .args(["/c", &line])
            .output()
            .expect("cmd runs on Windows");
        let created: Vec<PathBuf> = std::fs::read_dir(&dir)
            .expect("the directory")
            .filter_map(Result::ok)
            .map(|entry| entry.path())
            .filter(|path| path.file_name().is_some_and(|name| name != "a>b.cmd"))
            .collect();
        assert!(created.is_empty(), "the redirect wrote {created:?}");
        let _ = std::fs::remove_dir_all(&dir);
    }
}
/// The same template on a POSIX reader keeps one single-quoted word: the
/// Windows fix must not change what a shell body receives.
#[cfg(all(test, not(windows)))]
mod shell_line_tests {
    use super::{environment_line, Quoting, Values};
    use std::path::{Path, PathBuf};

    #[test]
    fn a_shell_line_is_still_posix_quoted() {
        let script = Path::new("/l/run 1.sh");
        let args: Vec<String> = Vec::new();
        let dirs: Vec<PathBuf> = Vec::new();
        let values = Values {
            plugin: Path::new("/p/weather.1m.sh"),
            cwd: Path::new("/p"),
            script_file: script,
            script_text: "",
            args: &args,
            shebang: "sh",
            shebang_abs: "/bin/sh",
            shebang_raw: "#!/bin/sh",
            script_body: "",
            dirs: &dirs,
            run: "",
        };
        let line =
            environment_line("sh {script}", &values, Quoting::Shell).expect("a rendered line");
        assert!(line.contains('\''), "one shell word: {line}");
    }
}
