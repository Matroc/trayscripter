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
| `command` | `;`-separated argv templates tried in order; the first whose program resolves runs. `{script}` is the body file this process wrote; empty runs that file directly |
| `script` | the body, written to a file and started by `command`. It runs the plugin: `{plugin}` is the plugin's own file, so `exec {shebang} {plugin} {args}` runs it where it lives |
| `path` | directories prepended to the child's `PATH`, `;` on Windows and `:` elsewhere. The default names the bash directories that exist on the machine (`C:/msys64/usr/bin`, `C:/Program Files/Git/usr/bin`, `C:/cygwin64/bin`), so the bash that starts the body is also findable inside it; empty elsewhere |
| `vars` | variables exported on top of the built-in set, as `{ name, value }` rows |
| `action_uses_environment` | whether `bash=` actions reuse this pair |
| `action_command`, `action_script` | the action's own pair, used when the toggle is off; blank inherits |

Which entry a plugin runs in comes from `[plugin_environments]` (`<name part> =
"<environment>"`) or the `environment` dropdown on its `Status` tab. A plugin
with no mapping, or one naming an entry that does not exist, runs in `Default`
(`Config::environment`, `src/config.rs`).

`command` is split on `;` and each candidate is split into argv with no shell,
and every token is rendered with the environment's values. The body is always
written to a file first (`Environment::prepare`, `src/exec.rs`): a file has no
argument-length limit, needs no quoting of the body into a command line, and
leaves the child's stdin free — which a streamable plugin's frames use.

## Placeholders

A placeholder is `{name}`, optionally with modifiers: `{name:raw}`,
`{name:slash}`, `{name:raw:slash}`. `${…}` is shell text and is left untouched.
The names come from `COMMAND_NAMES`, `BODY_NAMES` and `PRESENTATION_SCRIPT_NAMES`
in `src/exec.rs`. A layer names only what it knows: a command knows the body
file, a body knows the plugin, and a presentation body knows the line the
window runs.

| Placeholder | Resolves to | Accepted in |
|---|---|---|
| `{script}` | path of the body file written for this launch | `command`, `presentation_command` |
| `{script_dir}` | that file's directory | `command`, `presentation_command` |
| `{script_name}` | that file's name | `command`, `presentation_command` |
| `{script_posix}` | that path as a WSL2 distro sees it (`C:\a\b` → `/mnt/c/a/b`) | `command`, `presentation_command` |
| `{script_text}` | the body itself, quoted as one argument — for a command that carries it to another machine (`ssh host sh -c {script_text}`) | `command`, `presentation_command` |
| `{plugin}` | path of the plugin's own file, as this machine spells it | `script` only |
| `{plugin_dir}` | the plugin's directory (its package directory for a package) | `script` only |
| `{plugin_name}` | the plugin's file name | `script` only |
| `{plugin_rel}` | the plugin's path inside `{cwd}` — what a container reaches it by, since the host's absolute path does not exist there | `script` only |
| `{plugin_posix}` | the plugin path in distro form | `script` only |
| `{args}` | the item's arguments, one argv entry each (`param1`, `param2`, … in order); joined with spaces under `:raw` | `script` only |
| `{cwd}` | the working directory the child starts in (a packaged plugin's own directory, else the plugin's directory) | `command`, `script` |
| `{cwd_posix}` | the same in distro form | `command`, `script` |
| `{path}` | the entry's `path` directories, joined with `:` | `command`, `script` |
| `{shebang}` | the interpreter as a word: the plugin's shebang program (`bash`, `python3`, …), else `sh`; the login shell with `-l` for a plugin whose metadata sets `runInBash` | `script` only |
| `{shebang_abs}` | that interpreter resolved on `PATH` or in `path`, else the same word | `script` only |
| `{shebang_raw}` | the plugin's first line without `#!` | `script` only |
| `{command}` | `{shebang} {plugin} {args}`, already shell-quoted | `script` only |
| `{script_body}` | the plugin's own text, up to 1 MiB, inserted as written — for a target that cannot read this disk and cannot be sent the body | `script` only |
| `{run}` | the rendered environment command line | `presentation_script` only |

Modifiers:

| Modifier | Effect |
|---|---|
| `:raw` | insert the value with no quoting layer; the default quotes it for the reader |
| `:slash` | write a path's `\` as `/`; valid only on the path names above |

Values are quoted for whoever reads the text (`substitute`, `src/exec.rs`): one
POSIX shell word in a shell body, an AppleScript string literal in an
`osascript` body, a `cmd.exe` argument on a Windows command line, and one argv
entry when a command candidate is started without a shell. `{shebang}`,
`{shebang_raw}` and `{script_body}` are code and are inserted as written;
`{command}` and `{run}` are command lines and are quoted as one word in a shell.

A placeholder used in the wrong layer, an unknown name, an unknown modifier, or
`:slash` on a name that is not a path is refused by `validate_in`, and the
configuration page reports it on `Save and reload`; the message lists the names
that layer accepts. A name that belongs to the other layer is refused with
where it belongs: `{script}` inside a body is `{plugin}`, and the older
`{launcher}` spelling is refused as `{script}`. A template that names an unknown placeholder is an error,
not something the load replaces: the environment runs nothing, and the page
shows the sentence until it is fixed.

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
| `command` | `sh {script}` | `bash {script}` |
| `path` | empty | the bash directories that exist (`C:/msys64/usr/bin`, `C:/Program Files/Git/usr/bin`, `C:/cygwin64/bin`) |
| `script` | `#!/bin/sh\nexec {shebang} {plugin} {args}\n` | `#!/bin/sh\nexec {shebang} {plugin} {args}\n` |

```toml
[[environments]]
name = "Default"
command = "sh {script}"
script = "#!/bin/sh\nexec {shebang} {plugin} {args}\n"
path = ""
```

On Windows those two are `command = "bash {script}"` and a `path` naming the
bash directories that exist, so the body can `exec bash` without the command
listing absolute interpreter paths.

What a plugin sees: its own interpreter from the shebang line, the plugin's
working directory as `$PWD`, this machine's filesystem, and the arguments it
was given. The body `exec`s `{plugin}`, the plugin's own file, so `$0`,
`dirname "$0"` and a helper script beside it all work as they do when the
plugin is run by hand. On Windows the body is read by the first `bash` the
environment's `path` finds, else one on `PATH` (`src/platform/windows.rs`).

### MSYS2

Prerequisites: MSYS2 installed at `C:/msys64`, with its `bash` package.

| Field | Value |
|---|---|
| `command` | `C:/msys64/usr/bin/bash.exe {script}` |
| `script` | `#!/bin/sh\nexec {shebang} {plugin} {args}\n` |
| `path` | `C:/msys64/usr/bin` |

```toml
[[environments]]
name = "msys2"
command = "C:/msys64/usr/bin/bash.exe {script}"
script = "#!/bin/sh\nexec {shebang} {plugin} {args}\n"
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
| `command` | `"C:/Program Files/Git/bin/bash.exe" {script}` |
| `script` | `#!/bin/sh\nexec {shebang} {plugin} {args}\n` |
| `path` | `C:/Program Files/Git/usr/bin` |

```toml
[[environments]]
name = "git-bash"
command = "\"C:/Program Files/Git/bin/bash.exe\" {script}"
script = "#!/bin/sh\nexec {shebang} {plugin} {args}\n"
path = "C:/Program Files/Git/usr/bin"
```

The quoting around the program matters: the path contains spaces. What a plugin
sees is Git's bash with its `usr/bin` tools, the plugin directory as the working
directory, and the item arguments.

### Cygwin

Prerequisites: Cygwin installed at `C:/cygwin64`, with its `bash` package.

| Field | Value |
|---|---|
| `command` | `C:/cygwin64/bin/bash.exe {script}` |
| `script` | `#!/bin/sh\nexec {shebang} {plugin} {args}\n` |
| `path` | `C:/cygwin64/bin` |

```toml
[[environments]]
name = "cygwin"
command = "C:/cygwin64/bin/bash.exe {script}"
script = "#!/bin/sh\nexec {shebang} {plugin} {args}\n"
path = "C:/cygwin64/bin"
```

What a plugin sees: Cygwin's bash and tools, `/cygdrive/c/…` paths for this
disk, the plugin directory as the working directory, and the item arguments.

### WSL2

Prerequisites: `wsl` on `PATH` and a default distribution with `sh`. The body
names the script in the distro's own form, so `{script_posix}` is what makes
this work: inside a body `{plugin}` is a Windows path the distro cannot open,
while `{plugin_posix}` is the `/mnt/…` form it can. The body file itself
(`{script_posix}`) is written under the cache directory, which WSL2 also sees
under `/mnt/…`.

| Field | Value |
|---|---|
| `command` | `wsl -- sh {script_posix}` |
| `script` | `#!/bin/sh\nexec {shebang} {plugin_posix} {args}\n` |
| `path` | empty |

```toml
[[environments]]
name = "wsl2"
command = "wsl -- sh {script_posix}"
script = "#!/bin/sh\nexec {shebang} {plugin_posix} {args}\n"
path = ""
```

What a plugin sees: the default distribution's shell and Linux tools, the
plugin directory under `/mnt/<drive>/…`, and the item arguments. The Windows
`{path}` is not prepended inside the distro; its `PATH` is the distro's own.

### Docker

Prerequisites: a Docker-compatible CLI on `PATH` and the image named in
`command` (`alpine` in the preset) pulled or pullable. The plugin directory is
mounted at `/w` and made the working directory, and the directory holding the
body file is mounted read-only at `/b`.

| Field | Linux, macOS | Windows |
|---|---|---|
| `command` | `docker run --rm -v {script_dir}:/b:ro -v {cwd}:/w -w /w alpine sh /b/{script_name}` | `docker run --rm -v {script_dir:slash}:/b:ro -v {cwd:slash}:/w -w /w alpine sh /b/{script_name}` |
| `script` | `#!/bin/sh\nexec {shebang} /w/{plugin_rel:slash} {args}\n` | `#!/bin/sh\nexec {shebang} /w/{plugin_rel:slash} {args}\n` |
| `path` | empty | empty |

```toml
[[environments]]
name = "docker"
command = "docker run --rm -v {script_dir}:/b:ro -v {cwd}:/w -w /w alpine sh /b/{script_name}"
script = "#!/bin/sh\nexec {shebang} /w/{plugin_rel:slash} {args}\n"
path = ""
```

On Windows the volume arguments take the `:slash` form so Docker receives no
backslashes:

```toml
[[environments]]
name = "docker"
command = "docker run --rm -v {script_dir:slash}:/b:ro -v {cwd:slash}:/w -w /w alpine sh /b/{script_name}"
script = "#!/bin/sh\nexec {shebang} /w/{plugin_rel:slash} {args}\n"
path = ""
```

What a plugin sees: the image's `sh` and whatever the image ships, the plugin
directory mounted at `/w` and made the working directory, the body at
`/b/{script_name}`, and the item arguments. The body runs `/w/{plugin_rel}`,
because `{plugin}` — the host's absolute path — does not exist inside the
container; `$0` and `dirname "$0"` therefore point into `/w`, so a helper beside
the plugin resolves the same way as on the host. Only those two directories
cross into the container.
Substitute `podman` for `docker` and the same arguments work, because the
engine's `run`, `-v` and `-w` syntax is shared.

### SSH

Prerequisites: an `ssh` client, a reachable host, and `sh` there. The host
cannot read this disk, so the body is the plugin's own text
(`script = "{script_body}"`) and the command carries it as one quoted argument
(`{script_text}`): `ssh` runs `sh -c` with the text, and `$0` is `sh` there.

| Field | Value |
|---|---|
| `command` | `ssh user@host sh -c {script_text}` |
| `script` | `{script_body}` |
| `path` | empty |

```toml
[[environments]]
name = "ssh"
command = "ssh user@host sh -c {script_text}"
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
| `command` | `plink user@host sh -c {script_text}` |
| `script` | `{script_body}` |
| `path` | empty |

```toml
[[environments]]
name = "putty"
command = "plink user@host sh -c {script_text}"
script = "{script_body}"
path = ""
```

What a plugin sees is the same as the SSH recipe: the remote `sh`, home
directory and stdout; the script's text is what crosses.

## Presentation presets

The presentation pair is global. `presentation_command` must contain
`{script}`; `{run}` is the rendered environment line, so an action in any
recipe above still opens a window on this desktop. A preset also fills
`presentation_script`: `#!/bin/sh\nexec {run:raw}\n` (shell), `@echo off\n{run:raw}\n`
(batch), or the Terminal.app AppleScript body (`TERMINAL_APP_BODY` in
`src/settings.rs`, the same text as the macOS default in
`src/platform/macos.rs`). These presets are page data in `presentationPresets`
(`src/settings.rs`); no code reads them.

| Preset | Platforms | `presentation_command` |
|---|---|---|
| Default | all | the platform's own value, below |
| Terminal.app — waits for its shell, then runs the action | macOS | `osascript {script}` |
| kitty — tab in a running instance, else a new window | Linux, macOS | `kitten @ launch --type=tab {script} 2>/dev/null \|\| kitty --detach {script}` |
| Ghostty — new window | Linux | `ghostty -e {script}` |
| Ghostty — new window (macOS) | macOS | `open -na Ghostty.app --args -e {script}` |
| WezTerm — new window | Linux, macOS | `wezterm start -- {script}` |
| Alacritty — new window | Linux, macOS | `alacritty -e {script}` |
| GNOME Terminal — new window | Linux | `gnome-terminal -- {script}` |
| Konsole — new window | Linux | `konsole -e {script}` |
| foot — new window | Linux | `foot {script}` |
| xterm — new window | Linux | `xterm -e {script}` |
| Windows Terminal — new window | Windows | `wt -d {cwd} cmd /c {script}` (batch body) |

The Default row is `default_presentation_command` per platform: `osascript
{script}` on macOS; `$TERMINAL -e {script}` when `TERMINAL` is set on
Linux, otherwise the first installed of `x-terminal-emulator -e {script}`,
`gnome-terminal -- {script}`, `konsole -e {script}`, `alacritty -e
{script}`, `kitty {script}`, `wezterm start -- {script}`, `foot
{script}`, `xterm -e {script}`, falling back to `x-terminal-emulator -e
{script}`; `wt -d {cwd} cmd /c {script}` on Windows when `wt` is installed,
else `cmd /c start "" /k {script}`.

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
   `--log-level debug` and read the `environment: <plugin> via <program>`
   line to see which candidate was chosen.

A wrong environment shows up in one of three ways: an empty output with `no
environment command from … could be started; set the environment's command or
path` (none of the `;`-separated candidates resolved), a menu that arrives
without the tools a script expects (`path` names the wrong directory), or a
script that reports its own directory as its working directory when the target
expects a mount (the Docker recipe's `/w`).
