// The preset rows of the settings page: one place a script can run, or one
// window that can show it. `platform` and the platform's launch defaults come
// in as arguments, so none of this reads page state.

/* Named by what they do, because that is what the fields hold: the same three
   templates, filled in for a place a script can run. Each names the script in
   the form the place that runs it can read — a path for this machine, a mount
   for a container, the script itself for a host that cannot read this disk. */
export function environmentPresets(defaults, platform) {
  const body = defaults.environment_script;
  const fill = (command, path, script) => ({
    command,
    script: script === undefined ? body : script,
    path
  });
  // A body that names the script in the form the place reads: the distro sees
  // this disk under /mnt, the container sees the plugin directory at /w, and a
  // remote host sees only what arrives on stdin.
  return [
    { label: "Default", fields: fill(defaults.environment_command, defaults.environment_path) },
    { label: "MSYS2 — bash and Unix tools from C:/msys64", platforms: ["windows"],
      fields: fill("C:/msys64/usr/bin/bash.exe {script}", "C:/msys64/usr/bin") },
    { label: "Git for Windows — bash and Unix tools from Git", platforms: ["windows"],
      fields: fill("\"C:/Program Files/Git/bin/bash.exe\" {script}", "C:/Program Files/Git/usr/bin") },
    { label: "Cygwin — bash and Unix tools from C:/cygwin64", platforms: ["windows"],
      fields: fill("C:/cygwin64/bin/bash.exe {script}", "C:/cygwin64/bin") },
    { label: "WSL2 — scripts run in the default distro", platforms: ["windows"],
      fields: fill("wsl -- sh {script_posix}", "",
        "#!/bin/sh\nexec {shebang} {plugin_posix} {args}\n") },
    { label: "Docker — scripts run in a container", platforms: null,
      fields: fill(platform === "windows"
        ? "docker run --rm -v {script_dir:slash}:/b:ro -v {cwd:slash}:/w -w /w alpine sh /b/{script_name}"
        : "docker run --rm -v {script_dir}:/b:ro -v {cwd}:/w -w /w alpine sh /b/{script_name}",
        "", "#!/bin/sh\nexec {shebang} /w/{plugin_rel:slash} {args}\n") },
    { label: "SSH — the script itself runs on a remote host", platforms: null,
      fields: fill("ssh user@host sh -c {script_text}", "", "{script_body}") },
    { label: "PuTTY — the script itself runs on a remote host", platforms: ["windows"],
      fields: fill("plink user@host sh -c {script_text}", "", "{script_body}") }
  ];
}

/* Named by the window they open. A value of null means the shell body above. */
export function presentationPresets(defaults, platform) {
  const entry = (label, platforms, command, script) => ({
    label, platforms, fields: {
      presentation_command: command,
      presentation_script: script === undefined ? SHELL_PRESENTATION_BODY : script
    }
  });
  return [
    { label: "Default", fields: {
      presentation_command: defaults.presentation_command,
      presentation_script: defaults.presentation_script
    } },
    entry("Terminal.app — waits for its shell, then runs the action", ["macos"],
      "osascript {script}", TERMINAL_APP_BODY),
    entry("kitty — tab in a running instance, else a new window", ["linux", "macos"],
      "kitten @ launch --type=tab {script} 2>/dev/null || kitty --detach {script}"),
    entry("Ghostty — new window", ["linux"], "ghostty -e {script}"),
    entry("Ghostty — new window (macOS)", ["macos"], "open -na Ghostty.app --args -e {script}"),
    entry("WezTerm — new window", ["linux", "macos"], "wezterm start -- {script}"),
    entry("Alacritty — new window", ["linux", "macos"], "alacritty -e {script}"),
    entry("GNOME Terminal — new window", ["linux"], "gnome-terminal -- {script}"),
    entry("Konsole — new window", ["linux"], "konsole -e {script}"),
    entry("foot — new window", ["linux"], "foot {script}"),
    entry("xterm — new window", ["linux"], "xterm -e {script}"),
    entry("Windows Terminal — new window", ["windows"],
      "wt -d {cwd} cmd /c {script}", BATCH_PRESENTATION_BODY)
  ];
}

export function rowVisible(platforms, environment, platform) {
  if (!platforms) return true;
  return platforms.every((entry) => entry === "@actions"
    ? !environment || !environment.action_uses_environment
    : entry === platform);
}

export function matchingPreset(presets, target) {
  if (!target) return null;
  return presets.find((preset) => Object.keys(preset.fields)
    .every((key) => String(target[key] === undefined ? "" : target[key]) === preset.fields[key])) || null;
}

export function visiblePresets(presets, platform) {
  return presets.filter((preset) => !preset.platforms || preset.platforms.includes(platform));
}

export function applyFields(target, fields, rerender) {
  if (!target) return;
  for (const key of Object.keys(fields)) target[key] = fields[key];
  rerender();
}

/* A body that hands the environment line to the window's shell. */
const SHELL_PRESENTATION_BODY = "#!/bin/sh\nexec {run:raw}\n";

const BATCH_PRESENTATION_BODY = "@echo off\n{run:raw}\n";

/* Terminal.app takes a command as input to its login shell, so the window is
   opened, its shell waited for, and only then the command sent. The wait is
   bounded so a shell that never settles still gets it. */
const TERMINAL_APP_BODY = `on run
  set target to {run}
  tell application "Terminal"
    activate
    set t to do script ""
    set waited to 0
    repeat while (busy of t) and waited < 150
      delay 0.1
      set waited to waited + 1
    end repeat
    do script target in t
  end tell
end run
`;
