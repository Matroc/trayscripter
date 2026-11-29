//! The placeholder engine: what a template renders to, and where a launcher
//! lands.

mod common;

use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

use trayscripter::exec::{self, Context, Language, Quoting, Values};

fn sample<'a>(
    plugin: &'a Path,
    cwd: &'a Path,
    args: &'a [String],
    dirs: &'a [PathBuf],
) -> Values<'a> {
    Values {
        plugin,
        cwd,
        script_file: Path::new("/l/run-1.sh"),
        script_text: "#!/bin/sh\nexec sh /tmp/a b.sh\n",
        args,
        shebang: "sh",
        shebang_abs: "/bin/sh",
        shebang_raw: "/bin/sh -e",
        script_body: "#!/bin/sh\nexit 0\n",
        dirs,
        run: "",
    }
}

#[test]
fn the_default_body_renders_the_interpreter_the_script_and_its_arguments() {
    let args = vec!["x y".to_string(), "z".to_string()];
    let dirs: Vec<PathBuf> = Vec::new();
    let script = Path::new("/tmp/a b.sh");
    let values = sample(script, Path::new("/tmp"), &args, &dirs);
    let rendered = exec::substitute(
        "exec {shebang} {plugin} {args}",
        &values,
        Quoting::Shell,
        Context::Body,
    )
    .unwrap();
    assert_eq!(rendered, "exec sh '/tmp/a b.sh' 'x y' 'z'");
}

#[test]
fn the_posix_forms_are_what_a_distro_sees() {
    let dirs: Vec<PathBuf> = Vec::new();
    let script = Path::new("C:\\Users\\a b\\p.sh");
    let values = sample(script, Path::new("C:\\work dir"), &[], &dirs);
    let rendered = exec::substitute(
        "{plugin_posix} {cwd_posix}",
        &values,
        Quoting::Shell,
        Context::Body,
    )
    .unwrap();
    assert_eq!(rendered, "'/mnt/c/Users/a b/p.sh' '/mnt/c/work dir'");
    // A path that is already a path stays one.
    let unix = sample(Path::new("/tmp/a b.sh"), Path::new("/tmp/w"), &[], &dirs);
    assert_eq!(
        exec::substitute("{plugin_posix}", &unix, Quoting::Shell, Context::Body).unwrap(),
        "'/tmp/a b.sh'"
    );
}

#[test]
fn a_presentation_body_gets_the_environment_line_as_one_literal() {
    let dirs: Vec<PathBuf> = Vec::new();
    let mut values = sample(Path::new("/s.sh"), Path::new("/w"), &[], &dirs);
    values.run = "wsl -- sh '/mnt/c/x.sh'";
    let rendered = exec::substitute(
        "set target to {run}",
        &values,
        Quoting::AppleScript,
        Context::PresentationScript,
    )
    .unwrap();
    assert_eq!(rendered, "set target to \"wsl -- sh '/mnt/c/x.sh'\"");
}

#[test]
fn raw_inserts_the_value_without_a_quoting_layer() {
    let args = vec!["x y".to_string(), "z".to_string()];
    let dirs: Vec<PathBuf> = Vec::new();
    let values = sample(Path::new("/tmp/a b.sh"), Path::new("/tmp"), &args, &dirs);
    assert_eq!(
        exec::substitute("{command:raw}", &values, Quoting::Shell, Context::Body).unwrap(),
        "sh '/tmp/a b.sh' 'x y' 'z'"
    );
    assert_eq!(
        exec::substitute("{args:raw}", &values, Quoting::Shell, Context::Body).unwrap(),
        "x y z"
    );
    // A quoted line is one word: it is an argument, not a command to run.
    assert_eq!(
        exec::substitute("{command}", &values, Quoting::Shell, Context::Body).unwrap(),
        "'sh '\\''/tmp/a b.sh'\\'' '\\''x y'\\'' '\\''z'\\'''"
    );
}

#[test]
fn a_placeholder_from_the_other_layer_is_an_error() {
    let dirs: Vec<PathBuf> = Vec::new();
    let values = sample(Path::new("/s.sh"), Path::new("/w"), &[], &dirs);
    // A wrong-layer name is the same variant wherever it is found, and the
    // sentence still names what the layer accepts.
    let error = exec::validate_in("{run}", Context::Command).unwrap_err();
    assert!(matches!(error, exec::LaunchError::Template(_)), "{error:?}");
    let text = error.to_string();
    assert!(text.contains("unknown placeholder {run}"), "{text}");
    assert!(text.contains("script, script_dir"), "{text}");
    let rendered =
        exec::substitute("{run}", &values, Quoting::Shell, Context::Command).unwrap_err();
    assert_eq!(rendered.to_string(), text);

    let error = exec::validate_in("{bogus}", Context::PresentationScript).unwrap_err();
    let text = error.to_string();
    assert!(text.contains("unknown placeholder {bogus}"), "{text}");
    assert!(text.contains("run"), "{text}");
    assert!(exec::validate_in("{script} {script_posix:raw}", Context::Command).is_ok());
    // A body names the plugin, never the file the command runs.
    let rename = exec::validate_in("{script}", Context::Body)
        .unwrap_err()
        .to_string();
    assert!(rename.contains("{plugin}"), "{rename}");
    let old = exec::validate_in("{launcher}", Context::Command)
        .unwrap_err()
        .to_string();
    assert!(old.contains("called {script} now"), "{old}");
}

#[test]
fn slash_applies_to_paths_only_and_converts_separators() {
    let dirs: Vec<PathBuf> = Vec::new();
    let windows = sample(
        Path::new("C:/Users/a b/p.sh"),
        Path::new("C:\\Users\\a b\\p"),
        &[],
        &dirs,
    );
    assert_eq!(
        exec::substitute("{cwd:slash}", &windows, Quoting::Shell, Context::Body).unwrap(),
        "'C:/Users/a b/p'"
    );
    assert_eq!(
        exec::substitute(
            "{plugin_dir:slash:raw}",
            &windows,
            Quoting::Shell,
            Context::Body
        )
        .unwrap(),
        "C:/Users/a b"
    );
    let unix = sample(Path::new("/tmp/x.sh"), Path::new("/tmp/x"), &[], &dirs);
    assert_eq!(
        exec::substitute("{cwd:slash}", &unix, Quoting::Shell, Context::Body).unwrap(),
        "'/tmp/x'"
    );

    let error =
        exec::substitute("{args:slash}", &windows, Quoting::Shell, Context::Body).unwrap_err();
    assert!(
        error.to_string().contains(":slash converts a path"),
        "{error}"
    );
    let error =
        exec::substitute("{cwd:fold}", &windows, Quoting::Shell, Context::Body).unwrap_err();
    assert!(
        error.to_string().contains("unknown modifier :fold"),
        "{error}"
    );
}

/// A shell template keeps `${…}` as its own text: `${HOME}` is a variable, not a
/// placeholder, and an unterminated one is a typo worth reporting.
#[test]
fn shell_text_survives_and_unterminated_placeholders_do_not() {
    let dirs: Vec<PathBuf> = Vec::new();
    let values = sample(Path::new("/s.sh"), Path::new("/w"), &[], &dirs);
    assert_eq!(
        exec::substitute(
            "printf '%s' \"${HOME}/x {plugin}\"",
            &values,
            Quoting::Shell,
            Context::Body
        )
        .unwrap(),
        "printf '%s' \"${HOME}/x '/s.sh'\""
    );
    let error =
        exec::substitute("exec {script", &values, Quoting::Shell, Context::Body).unwrap_err();
    assert!(
        error.to_string().contains("unterminated placeholder"),
        "{error}"
    );
}

#[test]
fn a_command_list_and_its_arguments_are_split_the_way_the_loader_does() {
    assert_eq!(exec::split_command("a; b ;"), vec!["a", "b"]);
    assert_eq!(exec::split_command("   "), Vec::<&str>::new());
    assert_eq!(
        exec::parse_argv("wsl -- sh 'a b'").unwrap(),
        vec!["wsl", "--", "sh", "a b"]
    );
    assert_eq!(
        exec::parse_argv(r#"cmd "/c" "C:\a b\x.sh""#).unwrap(),
        vec!["cmd", "/c", r"C:\a b\x.sh"]
    );
    assert_eq!(exec::parse_argv("{stdin}").unwrap(), vec!["{stdin}"]);
    assert!(exec::parse_argv("sh 'a").is_err());
}

#[test]
fn the_environment_line_tries_its_candidates_with_the_window_shell() {
    let dirs: Vec<PathBuf> = Vec::new();
    let values = sample(Path::new("/s.sh"), Path::new("/w"), &[], &dirs);
    let mut here = Values { ..values };
    here.script_file = Path::new("/l/x.sh");
    assert_eq!(
        exec::environment_line("wsl -- sh {script}; bash {script}", &here, Quoting::Shell).unwrap(),
        "wsl -- sh '/l/x.sh' || bash '/l/x.sh'"
    );
    assert_eq!(
        exec::environment_line("", &here, Quoting::Shell).unwrap(),
        "'/l/x.sh'"
    );
    assert_eq!(
        exec::environment_line("wsl -- sh {script}", &here, Quoting::AppleScript).unwrap(),
        "\"wsl -- sh '/l/x.sh'\""
    );
}

#[test]
fn an_interpreter_is_read_from_the_shebang() {
    assert_eq!(exec::interpreter_of("/bin/sh -e").as_deref(), Some("sh"));
    assert_eq!(
        exec::interpreter_of("/usr/bin/env python3").as_deref(),
        Some("python3")
    );
    assert_eq!(
        exec::interpreter_of("/usr/bin/env -S bash -e").as_deref(),
        Some("bash")
    );
    // The name is written into a shell command unquoted, so only a plain word
    // is accepted.
    assert_eq!(exec::interpreter_of("/bin/sh; rm -rf /"), None);
    assert_eq!(exec::interpreter_of(""), None);

    let root = common::temp_dir("exec-shebang");
    let script = root.join("a.sh");
    common::write(&script, "#!/usr/bin/env ruby\nputs 1\n");
    assert_eq!(
        exec::shebang_of(&script).as_deref(),
        Some("/usr/bin/env ruby")
    );
    common::write(&script, "puts 1\n");
    assert_eq!(exec::shebang_of(&script), None);
}

/// A container mounts the plugin's directory; the host's absolute path does
/// not exist inside it, so a body that runs a plugin there names the plugin's
/// path inside that directory. A package nests its entry, and the relative path
/// carries the nesting.
#[test]
fn a_body_can_name_the_plugin_inside_its_own_directory() {
    let dirs: Vec<PathBuf> = Vec::new();
    let root = common::temp_dir("exec-plugin-rel");
    let script = root.join("a.sh");
    common::write(&script, "#!/bin/sh\nexit 0\n");
    let values = sample(&script, &root, &[], &dirs);
    assert_eq!(
        exec::substitute("{plugin_rel}", &values, Quoting::Argv, Context::Body).unwrap(),
        "a.sh"
    );
    // In a shell body the value is one quoted word, as every path is; the `/w/`
    // in front of it belongs to the target, not to this machine.
    assert_eq!(
        exec::substitute("/w/{plugin_rel}", &values, Quoting::Shell, Context::Body).unwrap(),
        "/w/'a.sh'"
    );
    // A packaged plugin's entry sits below the directory the container mounts.
    let nested = root.join("tools").join("x.sh");
    std::fs::create_dir_all(nested.parent().unwrap()).unwrap();
    common::write(&nested, "#!/bin/sh\nexit 0\n");
    let values = sample(&nested, &root, &[], &dirs);
    assert_eq!(
        exec::substitute("{plugin_rel:slash}", &values, Quoting::Argv, Context::Body).unwrap(),
        "tools/x.sh"
    );
    // A command names the body file, not the plugin: the name is a body's.
    assert!(exec::validate_in("{plugin_rel}", Context::Command)
        .unwrap_err()
        .to_string()
        .contains("unknown placeholder {plugin_rel}"));
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn the_script_body_is_inserted_as_written() {
    let dirs: Vec<PathBuf> = Vec::new();
    let root = common::temp_dir("exec-script-body");
    let script = root.join("a.sh");
    common::write(&script, "#!/bin/sh\nprintf '%s\\n' \"$1\"\n");
    let mut values = sample(&script, &root, &[], &dirs);
    values.script_body = "#!/bin/sh\nprintf '%s\\n' \"$1\"\n";
    // Script text, not a value: no quoting layer even without `:raw`.
    assert_eq!(
        exec::substitute("{script_body}", &values, Quoting::Shell, Context::Body).unwrap(),
        "#!/bin/sh\nprintf '%s\\n' \"$1\"\n"
    );
    assert!(
        exec::validate_in("{script_body}", Context::PresentationScript)
            .unwrap_err()
            .to_string()
            .contains("unknown placeholder {script_body}")
    );
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn a_launcher_is_private_executable_and_unique() {
    let root = common::temp_dir("exec-launcher");
    let dir = exec::launcher_dir(Some(&root));
    let first = exec::launcher_path(&dir, Language::Shell);
    exec::write_launcher(&first, "#!/bin/sh\nexec true\n").unwrap();
    let second = exec::launcher_path(&dir, Language::Shell);
    assert_ne!(first, second);
    assert!(second.extension().is_some_and(|ext| ext == "sh"));
    exec::write_launcher(&second, "#!/bin/sh\nexec false\n").unwrap();

    assert_eq!(
        std::fs::read_to_string(&first).unwrap(),
        "#!/bin/sh\nexec true\n"
    );
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let mode = std::fs::metadata(&first).unwrap().permissions().mode() & 0o777;
        assert_eq!(mode, 0o700);
    }
    assert!(exec::launcher_path(&dir, Language::AppleScript)
        .to_string_lossy()
        .ends_with(".applescript"));
}

/// A launcher left behind by a crashed run is removed by the next write, so the
/// cache directory cannot grow without bound.
#[test]
fn stale_launchers_are_pruned() {
    let root = common::temp_dir("exec-prune");
    let dir = exec::launcher_dir(Some(&root));
    std::fs::create_dir_all(&dir).unwrap();
    let stale = dir.join("run-1-1-1.sh");
    std::fs::write(&stale, "#!/bin/sh\n").unwrap();
    let old = SystemTime::now() - Duration::from_secs(3600);
    let times = std::fs::FileTimes::new().set_modified(old);
    std::fs::File::options()
        .write(true)
        .open(&stale)
        .unwrap()
        .set_times(times)
        .unwrap();

    let fresh = exec::launcher_path(&dir, Language::Shell);
    exec::write_launcher(&fresh, "#!/bin/sh\n").unwrap();
    assert!(!stale.exists(), "the stale launcher is still there");
    assert!(fresh.exists());
    let _ = std::fs::remove_dir_all(&root);
}

/// A command that runs something other than the body must prepare without a
/// writable directory: a sandboxed build (`HOME=/homeless-shelter`) and a user
/// whose cache directory is read-only both have none. A command that names the
/// body file still writes it — and still fails when it cannot.
#[test]
fn an_environment_that_does_not_name_the_launcher_needs_no_directory() {
    let root = common::temp_dir("exec-no-launcher");
    let script = root.join("p.1m.sh");
    std::fs::write(&script, "#!/bin/sh\necho hi\n").unwrap();
    // A file where the body directory would go: nothing can be created there.
    let blocked = root.join("blocked");
    std::fs::write(&blocked, b"not a directory").unwrap();
    let dirs: Vec<PathBuf> = Vec::new();
    let args: Vec<String> = Vec::new();
    let body = "#!/bin/sh\nexec {shebang} {plugin} {args}\n";
    let environment = |command: &'static str| exec::Environment {
        template: body,
        command,
        plugin: &script,
        cwd: &root,
        args: &args,
        dirs: &dirs,
        login: false,
    };

    // The body travels as text; no file, so no directory is needed.
    let carrying = if cfg!(windows) {
        "cmd /c echo {script_text}"
    } else {
        "sh -c echo {script_text}"
    };
    let prepared = environment(carrying)
        .prepare(&blocked)
        .expect("a command that carries the body needs no directory");
    let named: Vec<String> = prepared
        .command
        .get_args()
        .map(|arg| arg.to_string_lossy().into_owned())
        .collect();
    assert!(
        !named.iter().any(|arg| arg.contains("run-")),
        "no body file is named: {named:?}"
    );

    // Naming the file is what requires the directory.
    let naming = if cfg!(windows) {
        "cmd /c {script}"
    } else {
        "sh {script}"
    };
    assert!(environment(naming).prepare(&blocked).is_err());
    let _ = std::fs::remove_dir_all(&root);
}

/// The body is always written, because the command names it with `{script}`:
/// a body directory that cannot be created is reported, and a command that
/// starts the body by its path gets that path in its argv.
#[test]
fn prepare_writes_the_body_and_names_it_in_the_command() {
    let root = common::temp_dir("exec-body-file");
    let dir = root.join("run");
    let script = root.join("p.1m.sh");
    std::fs::write(&script, "#!/bin/sh\necho hi\n").unwrap();
    let dirs: Vec<PathBuf> = Vec::new();
    let args: Vec<String> = Vec::new();

    // A program every platform has, so the test measures the file and the
    // argv, not whether a shell happens to be installed.
    let command = if cfg!(windows) {
        "cmd /c {script}"
    } else {
        "sh {script}"
    };
    let environment = exec::Environment {
        template: "#!/bin/sh\nexec {shebang} {plugin} {args}\n",
        command,
        plugin: &script,
        cwd: &root,
        args: &args,
        dirs: &dirs,
        login: false,
    };
    let prepared = environment.prepare(&dir).expect("the body is written");
    let argv: Vec<String> = prepared
        .command
        .get_args()
        .map(|arg| arg.to_string_lossy().into_owned())
        .collect();
    // Exactly one argument is the body file, wherever the other arguments put
    // it (`sh` takes it first, `cmd /c` second).
    let named: Vec<&String> = argv.iter().filter(|arg| arg.ends_with(".sh")).collect();
    assert_eq!(named.len(), 1, "{argv:?}");
    let body = std::fs::read_to_string(named[0]).expect("the body file is there");
    assert!(body.contains("exec sh "), "{body}");
    assert!(body.contains("p.1m.sh"), "{body}");

    // A file where the body directory would go: nothing can be created there,
    // and prepare says so instead of spawning a command with no body.
    let blocked = root.join("blocked");
    std::fs::write(&blocked, b"not a directory").unwrap();
    assert!(environment.prepare(&blocked).is_err());
    let _ = std::fs::remove_dir_all(&root);
}
