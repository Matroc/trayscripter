# Where a script runs

This document is for someone who has to make a plugin run somewhere other than
the local shell: inside MSYS2, Git for Windows, Cygwin, WSL2, a container or a
remote host. It lists the template placeholders a launch body may use and gives
one recipe per target: the prerequisites, the `command`/`script`/`path` triple
the configuration page's preset writes, a configuration block to paste, and what
a plugin sees on the other side. The fields as the user meets them are described
in [the user guide](user-guide.md); the plugin-side environment variables are in
[the plugin reference](plugin-reference.md).

## The two pairs

Every launch is two composed text layers, and both are configuration values:

| Layer | Configuration keys | Decides |
|---|---|---|
| Presentation | `presentation_command`, `presentation_script` (global) | which window shows a `terminal=true` action |
| Environment | `command`, `script`, `path`, `vars` (per `[[environments]]` entry) | where the script runs |

Presentation wraps environment, which wraps the script. A `bash=` action runs in
the plugin's environment; `action_uses_environment = false` on the entry gives
actions their own `action_command`/`action_script`, and a blank action field
inherits the environment's.

An environment entry carries these keys (`Environment` in `src/config.rs`,
`deny_unknown_fields`):

| Key | Meaning |
|---|---|
| `name` | entry name; `Default` is reserved and matched case-insensitively |
| `command` | `;`-separated argv templates tried in order; the first whose program resolves runs. Empty runs the launcher directly |
| `script` | the body written to that launcher; a POSIX shell script unless `command` names another language |
| `path` | directories prepended to the child's `PATH`, `;` on Windows and `:` elsewhere |
| `vars` | variables exported on top of the built-in set, as `{ name, value }` rows |
| `action_uses_environment` | whether `bash=` actions reuse this pair |
| `action_command`, `action_script` | the action's own pair, used when the toggle is off; blank inherits |

Which entry a plugin runs in comes from `[plugin_environments]` (`<name part> =
"<environment>"`) or the `environment` dropdown on its `Status` tab. A plugin
with no mapping, or one naming an entry that does not exist, runs in `Default`
(`Config::environment`, `src/config.rs`).

`command` is split on `;` and each candidate is split into argv with no shell;
`{stdin}` is the one token removed from the argv, and its presence makes the
rendered body the child's standard input (`Environment::prepare`,
`src/exec.rs`). Every other token is rendered with the environment's values.

## Placeholders

A placeholder is `{name}`, optionally with modifiers: `{name:raw}`,
`{name:slash}`, `{name:raw:slash}`. `${…}` is shell text and is left untouched.
The names come from `SHARED_NAMES`, `ENVIRONMENT_ONLY` and `PRESENTATION_ONLY`
in `src/exec.rs`.

| Placeholder | Resolves to | Accepted in |
|---|---|---|
| `{script}` | path of the plugin or action script | environment, presentation |
| `{script_dir}` | the script's directory | environment, presentation |
| `{script_name}` | the script's file name | environment, presentation |
| `{script_posix}` | the script path as a WSL2 distro sees it (`C:\a\b` → `/mnt/c/a/b`) | environment, presentation |
| `{script_dir_posix}` | the script's directory in distro form | environment, presentation |
| `{args}` | the item's arguments, one argv entry each (`param1`, `param2`, … in order); joined with spaces under `:raw` | environment, presentation |
| `{cwd}` | the working directory the child starts in (a packaged plugin's own directory, else the script's) | environment, presentation |
| `{cwd_posix}` | the same in distro form | environment, presentation |
| `{launcher}` | the launcher file this body is written to | environment, presentation |
| `{launcher_posix}` | the launcher path in distro form | environment, presentation |
| `{launcher_dir}` | the launcher's directory | environment, presentation |
| `{launcher_name}` | the launcher's file name | environment, presentation |
| `{path}` | the entry's `path` directories, joined with `:` | environment, presentation |
| `{shebang}` | the interpreter as a word: the script's shebang program (`bash`, `python3`, …), else `sh`; the login shell with `-l` for a plugin whose metadata sets `runInBash` | environment, presentation |
| `{shebang_abs}` | that interpreter resolved on `PATH` or in `path`, else the same word | environment, presentation |
| `{shebang_raw}` | the script's first line without `#!` | environment, presentation |
| `{command}` | `{shebang} {script} {args}`, already shell-quoted | environment only |
| `{stdin}` | an argument removed from `command`: the rendered body goes to the child's stdin instead of a file | environment only |
| `{script_body}` | the plugin's own text, up to 1 MiB, inserted as written | environment only |
| `{run}` | the rendered environment command line | presentation only |

Modifiers:

| Modifier | Effect |
|---|---|
| `:raw` | insert the value with no quoting layer; the default quotes it for the reader |
| `:slash` | write a path's `\` as `/`; valid only on `script`, `script_dir`, `script_posix`, `cwd`, `cwd_posix`, `launcher`, `launcher_dir`, `launcher_name`, `path` |

Values are quoted for whoever reads the text (`substitute`, `src/exec.rs`): one
POSIX shell word in a shell body, an AppleScript string literal in an
`osascript` body, a `cmd.exe` argument on a Windows command line, and one argv
entry when a command candidate is started without a shell. `{shebang}`,
`{shebang_raw}` and `{script_body}` are code and are inserted as written;
`{command}` and `{run}` are command lines and are quoted as one word in a shell.

A placeholder used in the wrong layer, an unknown name, an unknown modifier, or
`:slash` on a name that is not a path is refused by `validate_in`, and the
configuration page reports it on `Save and reload`; the message lists the names
that layer accepts. `{stdin}` itself is the exception inside a body: a `script`
that names it fails with `{stdin} removes an argument from the environment
command; a script body cannot use it`.

## Recipes

Each triple below is what the Environments tab writes when that preset is
chosen (`environmentPresets` in `src/settings.rs`). The TOML blocks are the
same values written out; every key exists on `Environment`, so the file loads
unchanged. Replace `user@host` before use. A `[[environments]]` entry is
additive, and its name must be unique case-insensitively.

### Local shell

Prerequisites: none. This is the baseline every other recipe departs from.

| Field | Linux, macOS | Windows |
|---|---|---|
| `command` | `{launcher}` | `"C:/Program Files/Git/bin/bash.exe" {launcher}; "C:/msys64/usr/bin/bash.exe" {launcher}; bash {launcher}` |
| `script` | `#!/bin/sh\nexec {shebang} {script} {args}\n` | `#!/bin/sh\nexec {shebang} {script} {args}\n` |
| `path` | empty | empty |

```toml
[[environments]]
name = "Default"
command = "{launcher}"
script = "#!/bin/sh\nexec {shebang} {script} {args}\n"
path = ""
```

What a plugin sees: its own interpreter from the shebang line, the plugin's
working directory as `$PWD`, this machine's filesystem, and the arguments it
was given. On Windows the body is read by the first of Git's bash, MSYS2's bash
or a `bash` on `PATH` that exists, in that order (`src/platform/windows.rs`).

### MSYS2

Prerequisites: MSYS2 installed at `C:/msys64`, with its `bash` package.

| Field | Value |
|---|---|
| `command` | `C:/msys64/usr/bin/bash.exe {launcher}` |
| `script` | `#!/bin/sh\nexec {shebang} {script} {args}\n` |
| `path` | `C:/msys64/usr/bin` |

```toml
[[environments]]
name = "msys2"
command = "C:/msys64/usr/bin/bash.exe {launcher}"
script = "#!/bin/sh\nexec {shebang} {script} {args}\n"
path = "C:/msys64/usr/bin"
```

What a plugin sees: MSYS2's bash and GNU tools on `PATH`, `C:/…` paths
translated by MSYS2's runtime, the plugin directory as the working directory,
and the item arguments. The `path` entry stays out of the tray's own `PATH`,
where MSYS2's `find.exe` and `sort.exe` would shadow Windows' own.

### Git for Windows

Prerequisites: Git for Windows installed; its bash lives in `bin` and its Unix
tools in `usr/bin`.

| Field | Value |
|---|---|
| `command` | `"C:/Program Files/Git/bin/bash.exe" {launcher}` |
| `script` | `#!/bin/sh\nexec {shebang} {script} {args}\n` |
| `path` | `C:/Program Files/Git/usr/bin` |

```toml
[[environments]]
name = "git-bash"
command = "\"C:/Program Files/Git/bin/bash.exe\" {launcher}"
script = "#!/bin/sh\nexec {shebang} {script} {args}\n"
path = "C:/Program Files/Git/usr/bin"
```

The quoting around the program matters: the path contains spaces. What a plugin
sees is Git's bash with its `usr/bin` tools, the plugin directory as the working
directory, and the item arguments.

### Cygwin

Prerequisites: Cygwin installed at `C:/cygwin64`, with its `bash` package.

| Field | Value |
|---|---|
| `command` | `C:/cygwin64/bin/bash.exe {launcher}` |
| `script` | `#!/bin/sh\nexec {shebang} {script} {args}\n` |
| `path` | `C:/cygwin64/bin` |

```toml
[[environments]]
name = "cygwin"
command = "C:/cygwin64/bin/bash.exe {launcher}"
script = "#!/bin/sh\nexec {shebang} {script} {args}\n"
path = "C:/cygwin64/bin"
```

What a plugin sees: Cygwin's bash and tools, `/cygdrive/c/…` paths for this
disk, the plugin directory as the working directory, and the item arguments.

### WSL2

Prerequisites: `wsl` on `PATH` and a default distribution with `sh`. The body
names the script in the distro's own form, so `{script_posix}` is what makes
this work: the default body's `{script}` is a Windows path the distro cannot
open.

| Field | Value |
|---|---|
| `command` | `wsl -- sh {launcher_posix}` |
| `script` | `#!/bin/sh\nexec {shebang} {script_posix} {args}\n` |
| `path` | empty |

```toml
[[environments]]
name = "wsl2"
command = "wsl -- sh {launcher_posix}"
script = "#!/bin/sh\nexec {shebang} {script_posix} {args}\n"
path = ""
```

What a plugin sees: the default distribution's shell and Linux tools, the
plugin directory under `/mnt/<drive>/…`, and the item arguments. The Windows
`{path}` is not prepended inside the distro; its `PATH` is the distro's own.

### Docker

Prerequisites: a Docker-compatible CLI on `PATH` and the image named in
`command` (`alpine` in the preset) pulled or pullable. The plugin directory is
mounted at `/w` and made the working directory; the launcher directory is
mounted read-only at `/l`.

| Field | Linux, macOS | Windows |
|---|---|---|
| `command` | `docker run --rm -v {launcher_dir}:/l:ro -v {cwd}:/w -w /w alpine sh /l/{launcher_name}` | `docker run --rm -v {launcher_dir:slash}:/l:ro -v {cwd:slash}:/w -w /w alpine sh /l/{launcher_name}` |
| `script` | `#!/bin/sh\nexec sh ./{script_name} {args}\n` | `#!/bin/sh\nexec sh ./{script_name} {args}\n` |
| `path` | empty | empty |

```toml
[[environments]]
name = "docker"
command = "docker run --rm -v {launcher_dir}:/l:ro -v {cwd}:/w -w /w alpine sh /l/{launcher_name}"
script = "#!/bin/sh\nexec sh ./{script_name} {args}\n"
path = ""
```

On Windows the volume arguments take the `:slash` form so Docker receives no
backslashes:

```toml
[[environments]]
name = "docker"
command = "docker run --rm -v {launcher_dir:slash}:/l:ro -v {cwd:slash}:/w -w /w alpine sh /l/{launcher_name}"
script = "#!/bin/sh\nexec sh ./{script_name} {args}\n"
path = ""
```

What a plugin sees: the image's `sh` and whatever the image ships, `/w` as the
working directory (the plugin directory, with the script as
`./{script_name}`), the launcher at `/l/{launcher_name}`, and the item
arguments. Only the working directory and the launcher directory cross into
the container, so a plugin that reads a file outside them sees nothing there.
Substitute `podman` for `docker` and the same arguments work, because the
engine's `run`, `-v` and `-w` syntax is shared.

### SSH

Prerequisites: an `ssh` client, a reachable host, and `sh` there. The host
cannot read this disk, so `{script_body}` travels: the body makes the plugin's
own text the child's input, and `{stdin}` hands that body to `sh`.

| Field | Value |
|---|---|
| `command` | `ssh user@host sh {stdin}` |
| `script` | `{script_body}` |
| `path` | empty |

```toml
[[environments]]
name = "ssh"
command = "ssh user@host sh {stdin}"
script = "{script_body}"
path = ""
```

What a plugin sees: the remote host's `sh` and tools, the remote user's home
directory, and the plugin's stdout, which comes back over the connection. The
script's own text is all that crosses, so a remote environment cannot pass item
arguments or read a file beside the plugin; a target that needs either mounts
the directory (the Docker recipe) or accepts arguments in the script itself.

### PuTTY

Prerequisites: `plink` on `PATH`, a reachable host with `sh`, and the host key
already accepted — a first connection asks for it interactively, and a tray has
no terminal for that prompt.

| Field | Value |
|---|---|
| `command` | `plink user@host sh {stdin}` |
| `script` | `{script_body}` |
| `path` | empty |

```toml
[[environments]]
name = "putty"
command = "plink user@host sh {stdin}"
script = "{script_body}"
path = ""
```

What a plugin sees is the same as the SSH recipe: the remote `sh`, home
directory and stdout; the script's text is what crosses.

## Presentation presets

The presentation pair is global. `presentation_command` must contain
`{launcher}`; `{run}` is the rendered environment line, so an action in any
recipe above still opens a window on this desktop. A preset also fills
`presentation_script`: `#!/bin/sh\nexec {run:raw}\n` (shell), `@echo off\n{run:raw}\n`
(batch), or the Terminal.app AppleScript body (`TERMINAL_APP_BODY` in
`src/settings.rs`, the same text as the macOS default in
`src/platform/macos.rs`). These presets are page data in `presentationPresets`
(`src/settings.rs`); no code reads them.

| Preset | Platforms | `presentation_command` |
|---|---|---|
| Default | all | the platform's own value, below |
| Terminal.app — waits for its shell, then runs the action | macOS | `osascript {launcher}` |
| kitty — tab in a running instance, else a new window | Linux, macOS | `kitten @ launch --type=tab {launcher} 2>/dev/null \|\| kitty --detach {launcher}` |
| Ghostty — new window | Linux | `ghostty -e {launcher}` |
| Ghostty — new window (macOS) | macOS | `open -na Ghostty.app --args -e {launcher}` |
| WezTerm — new window | Linux, macOS | `wezterm start -- {launcher}` |
| Alacritty — new window | Linux, macOS | `alacritty -e {launcher}` |
| GNOME Terminal — new window | Linux | `gnome-terminal -- {launcher}` |
| Konsole — new window | Linux | `konsole -e {launcher}` |
| foot — new window | Linux | `foot {launcher}` |
| xterm — new window | Linux | `xterm -e {launcher}` |
| Windows Terminal — new window | Windows | `wt -d {cwd} cmd /c {launcher}` (batch body) |

The Default row is `default_presentation_command` per platform: `osascript
{launcher}` on macOS; `$TERMINAL -e {launcher}` when `TERMINAL` is set on
Linux, otherwise the first installed of `x-terminal-emulator -e {launcher}`,
`gnome-terminal -- {launcher}`, `konsole -e {launcher}`, `alacritty -e
{launcher}`, `kitty {launcher}`, `wezterm start -- {launcher}`, `foot
{launcher}`, `xterm -e {launcher}`, falling back to `x-terminal-emulator -e
{launcher}`; `wt -d {cwd} cmd /c {launcher}` on Windows when `wt` is installed,
else `cmd /c start "" /k {launcher}`.

## Testing an environment

Two minutes, once per environment:

1. Write a plugin that reports what it can see:

   ```sh
   #!/bin/sh
   echo "PATH | length=120"
   echo "---"
   echo "$PATH"
   echo "--"
   echo "$(uname -a)"
   echo "--"
   echo "$PWD"
   ```

   Name it with an interval (`probe.1m.sh`) and place it in a plugin directory.

2. Map it to the environment (`[plugin_environments]` in the configuration
   file, or the `environment` dropdown on its `Status` tab, which applies at
   once).

3. Run it once from the command line and read the output:
   `trayscripter --dump probe.1m.sh`. A runner that is not found is logged
   rather than reported in the menu, so start the tray once with
   `--log-level debug` and read the `environment: <launcher> via <program>`
   line to see which candidate was chosen.

A wrong environment shows up in one of three ways: an empty output with `no
environment command from … could be started; set the environment's command or
path` (none of the `;`-separated candidates resolved), a menu that arrives
without the tools a script expects (`path` names the wrong directory), or a
script that reports its own directory as its working directory when the target
expects a mount (the Docker recipe's `/w`).
