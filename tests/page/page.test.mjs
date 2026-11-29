// Tests for the settings page's pure logic.
//
// The page is one script that starts on `DOMContentLoaded`; the stubs below let
// it load without a DOM and without a timer firing, so the functions it defines
// can be called directly. `node --test` needs no packages, which is why the job
// in CI is one line.

import { readFileSync } from "node:fs";
import * as format from "../../assets/settings/page/format.mjs";
import * as draftModule from "../../assets/settings/page/draft.mjs";
import * as presets from "../../assets/settings/page/presets.mjs";
import * as fields from "../../assets/settings/page/fields.mjs";
import * as diff from "../../assets/settings/page/diff.mjs";
import * as deeplink from "../../assets/settings/page/deeplink.mjs";
import vm from "node:vm";
import { test } from "node:test";
import assert from "node:assert/strict";

function loadPage() {
  // The page imports its formatting module; that line is dropped here and the
  // module's own exports are put on the context instead, so the rest of the
  // script can run as a plain script under `vm`.
  const source = readFileSync(
    new URL("../../assets/settings/app.js", import.meta.url),
    "utf8",
  ).replace(/import\s*\{[^}]*\}\s*from\s*"\.\/page\/[a-z]+\.mjs";/g, "");
  const noop = () => {};
  const element = () => ({
    style: {},
    classList: { add: noop, remove: noop, toggle: noop, contains: () => false },
    append: noop,
    appendChild: noop,
    setAttribute: noop,
    addEventListener: noop,
    remove: noop,
    children: [],
  });
  const document = {
    addEventListener: noop,
    createElement: element,
    getElementById: () => null,
    querySelector: () => null,
    querySelectorAll: () => [],
    body: element(),
    documentElement: element(),
    title: "",
  };
  const context = {
    document,
    // The script reads `location.search` at load time to spot the one-prompt
    // page, so the global has to exist even though no navigation happens.
    location: { search: "", href: "http://127.0.0.1/" },
    window: {
      addEventListener: noop,
      removeEventListener: noop,
      matchMedia: () => ({ matches: false, addEventListener: noop }),
      location: { search: "", href: "http://127.0.0.1/" },
      devicePixelRatio: 1,
    },
    navigator: { clipboard: { writeText: async () => {} } },
    console,
    setTimeout: () => 0,
    clearTimeout: noop,
    setInterval: () => 0,
    clearInterval: noop,
    fetch: async () => ({ ok: false, json: async () => ({}) }),
    ...format,
    ...draftModule,
    ...presets,
    ...fields,
    ...diff,
    ...deeplink,
    URLSearchParams,
    JSON,
    Date,
    Math,
  };
  vm.createContext(context);
  vm.runInContext(source, context);
  return context;
}

test("an interval reads as the shortest unit that fits", () => {
  assert.equal(format.formatInterval(90), "1m30s");
  assert.equal(format.formatInterval(120), "2m");
  assert.equal(format.formatInterval(3720), "1h2m");
  assert.equal(format.formatInterval(45), "45s");
  assert.equal(format.formatInterval(0.25), "250ms");
  assert.equal(format.formatAge(null), "never");
});

test("a plugin's title falls back to its name", () => {
  assert.equal(format.metadataTitle({ metadata: { title: "Custom" }, name: "n" }), "Custom");
  assert.equal(format.metadataTitle({ metadata: {}, name: "n" }), "n");
});

// The snapshot sends plugin fields as JSON values, so a field read as a
// function throws inside the list render and empties the page. The status
// helper is where that happened.
/// Every module the page imports has to be served and injected here: an import
/// the page has but the test does not is a ReferenceError in the browser, which
/// is invisible to `node --check` and empties the page.
test("the page imports every module it uses", () => {
  const source = readFileSync(
    new URL("../../assets/settings/app.js", import.meta.url),
    "utf8",
  );
  for (const module of ["format", "draft", "presets", "fields", "diff", "deeplink"]) {
    assert.ok(
      source.includes(`from "./page/${module}.mjs"`),
      `app.js does not import ./page/${module}.mjs`,
    );
  }
});

test("a blocked plugin is reported before anything else", () => {
  const page = loadPage();
  const status = page.pluginStatus({
    name: "swiftbar-updates",
    blocked: 'environment "docker" is broken',
  });
  assert.equal(status.className, "marker error");
  assert.match(status.title, /is broken/);
});

test("a run failure, a diagnostic and a running plugin are distinguishable", () => {
  const page = loadPage();
  assert.equal(page.pluginStatus({ error: { message: "x" } }).className, "marker error");
  assert.equal(
    page.pluginStatus({ output: { diagnostics: ["a", "b"] } }).title,
    "2 diagnostics",
  );
  assert.equal(page.pluginStatus({ running: true }).title, "running");
  assert.equal(page.pluginStatus({}).title, "");
});

// ---- the draft → configuration coercion ----

import { configFrom, draftFrom } from "../../assets/settings/page/draft.mjs";

function draft(overrides) {
  return {
    timeout_secs: "120",
    tray_scale: "1",
    plugin_dirs: ["/p"],
    overrides: [],
    refresh_env_allowed: [],
    plugin_environments: {},
    environments: [
      {
        name: "Default",
        command: "sh {script}",
        script: "exec {plugin}",
        path: "",
        vars: [],
        action_uses_environment: true,
        action_command: "",
        action_script: "",
      },
    ],
    ...overrides,
  };
}

test("a draft copy does not follow the form", () => {
  const original = { a: [1] };
  const copy = draftFrom(original);
  copy.a.push(2);
  assert.deepEqual(original.a, [1]);
});

test("a whole number and a positive scale become numbers", () => {
  const config = configFrom(draft(), "/fallback");
  assert.equal(config.timeout_secs, 120);
  assert.equal(config.tray_scale, 1);
  assert.equal(configFrom(draft({ tray_scale: "1.5" }), "/f").tray_scale, 1.5);
  assert.throws(() => configFrom(draft({ timeout_secs: "12s" }), "/f"), /whole number/);
  assert.throws(() => configFrom(draft({ tray_scale: "0" }), "/f"), /positive number/);
});

test("empty rows are dropped and the fallback directory is used", () => {
  const config = configFrom(
    draft({
      plugin_dirs: ["  ", "/keep", ""],
      overrides: [{ path: " " }, { path: "**/x.sh", enabled: false }],
      refresh_env_allowed: [" A ", ""],
    }),
    "/fallback",
  );
  assert.deepEqual(config.plugin_dirs, ["/keep"]);
  assert.deepEqual(config.overrides.map((o) => o.path), ["**/x.sh"]);
  assert.deepEqual(config.refresh_env_allowed, ["A"]);
  assert.deepEqual(configFrom(draft({ plugin_dirs: [""] }), "/fallback").plugin_dirs,
    ["/fallback"]);
});

test("an environment's variables keep only named rows", () => {
  const config = configFrom(
    draft({
      environments: [
        {
          ...draft().environments[0],
          vars: [{ name: " A ", value: "1" }, { name: "", value: "x" }, { name: "B" }],
        },
      ],
    }),
    "/f",
  );
  assert.deepEqual(config.environments[0].vars, [
    { name: "A", value: "1" },
    { name: "B", value: "" },
  ]);
});

test("the environment naming rules are enforced", () => {
  const named = (name, index = 1) => {
    const first = draft().environments[0];
    const entry = { ...first, name };
    return draft({ environments: index === 0 ? [entry] : [first, entry] });
  };
  assert.equal(configFrom(named("docker"), "/f").environments[1].name, "docker");
  assert.throws(() => configFrom(named(""), "/f"), /needs a name/);
  assert.throws(() => configFrom(named("Default"), "/f"), /reserved/);
  const twice = draft({
    environments: [draft().environments[0], { ...draft().environments[0], name: "x" },
      { ...draft().environments[0], name: "X" }],
  });
  assert.throws(() => configFrom(twice, "/f"), /unique/);
  assert.throws(() => configFrom(named("bad\tname"), "/f"), /control characters/);
  assert.throws(() => configFrom(named("x".repeat(65)), "/f"), /too long/);
});

test("a mapping to the default is dropped, not stored", () => {
  const config = configFrom(
    draft({
      plugin_environments: { a: " Default ", b: "docker", c: "" },
    }),
    "/f",
  );
  assert.deepEqual(config.plugin_environments, { b: "docker" });
});

// ---- the presets ----

import {
  environmentPresets,
  matchingPreset,
  presentationPresets,
  rowVisible,
  visiblePresets,
} from "../../assets/settings/page/presets.mjs";

const defaults = {
  environment_command: "bash {script}",
  environment_script: "#!/bin/sh\nexec {shebang} {plugin} {args}\n",
  environment_path: "C:/msys64/usr/bin;C:/Program Files/Git/usr/bin",
  presentation_command: "osascript {script}",
  presentation_script: "on run\nend run\n",
};

const byLabel = (presets, prefix) =>
  presets.find((preset) => preset.label.startsWith(prefix));

test("Default restores the platform's own templates, path included", () => {
  const preset = byLabel(environmentPresets(defaults, "windows"), "Default");
  assert.equal(preset.fields.command, "bash {script}");
  assert.equal(preset.fields.path, defaults.environment_path);
  assert.equal(preset.fields.script, defaults.environment_script);
});

test("the Windows-only presets appear only on Windows", () => {
  const windows = visiblePresets(environmentPresets(defaults, "windows"), "windows")
    .map((p) => p.label);
  const linux = visiblePresets(environmentPresets(defaults, "linux"), "linux")
    .map((p) => p.label);
  assert.ok(windows.some((label) => label.startsWith("MSYS2")));
  assert.ok(windows.some((label) => label.startsWith("PuTTY")));
  assert.ok(!linux.some((label) => label.startsWith("MSYS2")));
  assert.ok(linux.some((label) => label.startsWith("Docker")));
});

test("a remote preset carries the script as an argument, not a path", () => {
  const ssh = byLabel(environmentPresets(defaults, "linux"), "SSH");
  assert.match(ssh.fields.command, /\{script_text\}/);
  assert.equal(ssh.fields.script, "{script_body}");
  assert.equal(ssh.fields.path, "");
});

test("a container preset mounts the body file's directory", () => {
  const windows = byLabel(environmentPresets(defaults, "windows"), "Docker");
  assert.match(windows.fields.command, /-v \{script_dir:slash\}:\/b:ro/);
  const unix = byLabel(environmentPresets(defaults, "linux"), "Docker");
  assert.match(unix.fields.command, /-v \{script_dir\}:\/b:ro/);
  assert.ok(!unix.fields.command.includes(":slash"));
});

test("a preset matches only when every field matches", () => {
  const presets = environmentPresets(defaults, "linux");
  const target = { ...byLabel(presets, "Docker").fields };
  assert.equal(matchingPreset(presets, target)?.label, byLabel(presets, "Docker").label);
  target.command = "docker run --rm alpine sh /b/{script_name}";
  assert.equal(matchingPreset(presets, target), null);
});

test("row visibility follows the platform and the action toggle", () => {
  assert.equal(rowVisible(["windows"], null, "windows"), true);
  assert.equal(rowVisible(["windows"], null, "linux"), false);
  assert.equal(rowVisible(null, null, "linux"), true);
  const own = { action_uses_environment: false };
  const shared = { action_uses_environment: true };
  assert.equal(rowVisible(["@actions"], own, "linux"), true);
  assert.equal(rowVisible(["@actions"], shared, "linux"), false);
});

test("the presentation presets name the body file and keep the platform's own", () => {
  const presets = presentationPresets(defaults, "macos");
  const custom = byLabel(presets, "Default");
  assert.equal(custom.fields.presentation_command, defaults.presentation_command);
  assert.equal(custom.fields.presentation_script, defaults.presentation_script);
  const terminal = byLabel(presets, "Terminal.app");
  assert.match(terminal.fields.presentation_command, /\{script\}/);
  assert.ok(!visiblePresets(presets, "linux").some((p) => p.label.startsWith("Terminal.app")));
});

// ---- what a region shows ----

import { signature } from "../../assets/settings/page/diff.mjs";

const node = (over) => ({
  nodeType: 1,
  tagName: "DIV",
  id: "",
  className: "",
  attributes: [],
  dataset: {},
  children: [],
  ...over,
});

test("the same node twice has the same signature", () => {
  const row = node({ textContent: "Menu" });
  assert.equal(signature(row), signature(node({ textContent: "Menu" })));
});

test("a changed text, attribute or state changes the signature", () => {
  const base = node({
    attributes: [{ name: "title", value: "a" }],
    textContent: "Inbox",
  });
  assert.notEqual(signature(base), signature(node({ textContent: "Inbox 2" })));
  assert.notEqual(
    signature(base),
    signature(node({ attributes: [{ name: "title", value: "b" }], textContent: "Inbox" })),
  );
  assert.notEqual(signature(base), signature(node({ textContent: "Inbox", open: true })));
  assert.notEqual(signature(base), signature(node({ textContent: "Inbox", checked: true })));
});

test("a parent's signature carries its children's text", () => {
  const child = (text) => node({ tagName: "SPAN", textContent: text });
  const parent = (text) => node({ children: [child(text)] });
  assert.notEqual(signature(parent("one")), signature(parent("two")));
  // A parent never reports its own text, which would duplicate the children's.
  assert.equal(signature(parent("one")), signature({ ...parent("one"), textContent: "x" }));
});

test("an empty signature is what an empty region compares to", () => {
  assert.equal(signature(null), "");
  // A leaf carries its own text, which is empty here.
  assert.equal(signature(node()), "DIV|||x=");
});

// ---- the row registry ----

import {
  ENVIRONMENT_FIELDS,
  LEVELS,
  PRESENTATION_FIELDS,
  SETTINGS_FIELDS,
} from "../../assets/settings/page/fields.mjs";

const ALL_ROWS = [...SETTINGS_FIELDS, ...ENVIRONMENT_FIELDS, ...PRESENTATION_FIELDS];

test("every row names a key, a label and a kind", () => {
  for (const row of ALL_ROWS) {
    assert.equal(row.length, 6, `${row[0]} has six columns`);
    const [key, label, kind] = row;
    assert.match(key, /^[a-z_]+$/, `${key} is a configuration key`);
    assert.ok(label && typeof label === "string", `${key} has a label`);
    assert.ok(
      ["narrow", "wide", "area", "code", "toggle", "choice"].includes(kind),
      `${key} has a known kind: ${kind}`,
    );
  }
});

test("a key appears once across the three sections", () => {
  const seen = new Map();
  for (const row of ALL_ROWS) {
    assert.ok(!seen.has(row[0]), `${row[0]} appears twice`);
    seen.set(row[0], row[1]);
  }
});

test("the script fields say script, not body", () => {
  const label = (rows, key) => rows.find((row) => row[0] === key)?.[1];
  assert.equal(label(ENVIRONMENT_FIELDS, "script"), "Environment script");
  assert.equal(label(ENVIRONMENT_FIELDS, "action_script"), "Action script");
  assert.equal(label(PRESENTATION_FIELDS, "presentation_script"), "Presentation script");
});

test("a choice offers exactly the values the configuration accepts", () => {
  const choice = (rows, key) => rows.find((row) => row[0] === key)[4];
  assert.deepEqual(choice(SETTINGS_FIELDS, "log_level"), LEVELS);
  assert.deepEqual(choice(SETTINGS_FIELDS, "url_access"), ["all", "cli", "internal", "off"]);
  assert.deepEqual(choice(SETTINGS_FIELDS, "menu_renderer"), ["auto", "native", "rich"]);
  assert.deepEqual(choice(SETTINGS_FIELDS, "menu_surface"), [
    "auto",
    "layer-shell",
    "fullscreen",
    "x11",
  ]);
  for (const row of ALL_ROWS) {
    if (row[2] === "choice") assert.ok(Array.isArray(row[4]) && row[4].length > 1, row[0]);
    else assert.equal(row[4], null, `${row[0]} has no options`);
  }
});

test("platform gating names only platforms the configuration knows", () => {
  for (const row of ALL_ROWS) {
    for (const entry of row[5] || []) {
      assert.ok(
        ["linux", "macos", "windows", "@actions"].includes(entry),
        `${row[0]} names ${entry}`,
      );
    }
  }
  const gated = (rows, key) => rows.find((row) => row[0] === key)[5];
  assert.deepEqual(gated(SETTINGS_FIELDS, "tray_compact"), ["macos"]);
  assert.deepEqual(gated(SETTINGS_FIELDS, "menu_surface"), ["linux"]);
  assert.deepEqual(gated(SETTINGS_FIELDS, "auto_chmod"), ["linux", "macos"]);
  assert.deepEqual(gated(ENVIRONMENT_FIELDS, "action_script"), ["@actions"]);
  assert.deepEqual(gated(ENVIRONMENT_FIELDS, "action_command"), ["@actions"]);
});

test("the rows a configuration needs are present", () => {
  const keys = SETTINGS_FIELDS.map((row) => row[0]);
  for (const key of [
    "timeout_secs",
    "run_at_startup",
    "always_show_app_tray",
    "url_access",
    "menu_renderer",
    "menu_backdrop",
    "menu_shadow",
    "hide_empty_icon_column",
  ]) {
    assert.ok(keys.includes(key), `${key} has a row`);
  }
  assert.deepEqual(
    ENVIRONMENT_FIELDS.map((row) => row[0]),
    ["script", "command", "path", "action_uses_environment", "action_script", "action_command"],
  );
});

test("a page URL picks the tab a menu row named", () => {
  // The app's own `Settings` row names a top-level tab and no plugin; it used
  // to open on `Plugins` because only a plugin deep link was understood.
  assert.deepEqual(deeplink.deepLinkFrom("?ticket=abc&tab=settings"), { tab: "settings" });
  assert.deepEqual(deeplink.deepLinkFrom("?tab=logs"), { tab: "logs" });
  // A plugin's row opens that plugin on the detail tab it named.
  assert.deepEqual(deeplink.deepLinkFrom("?plugin=overview&tab=output"),
    { plugin: "overview", tab: "output" });
  // A row that names no detail tab lands on the plugin's output, which is the
  // view that says what it just did.
  assert.deepEqual(deeplink.deepLinkFrom("?plugin=overview"), { plugin: "overview", tab: "output" });
  // `diagnostics` is the documented name for that view.
  assert.deepEqual(deeplink.deepLinkFrom("?plugin=overview&tab=diagnostics"),
    { plugin: "overview", tab: "output" });
  assert.ok(deeplink.DETAIL_TABS.includes(deeplink.deepLinkFrom("?plugin=overview").tab));
  // Nothing named, or a tab that does not exist, leaves the default page.
  assert.equal(deeplink.deepLinkFrom(""), null);
  assert.equal(deeplink.deepLinkFrom("?ticket=abc"), null);
  assert.equal(deeplink.deepLinkFrom("?tab=diagnostics"), null);
  assert.deepEqual(deeplink.TOP_TABS, ["plugins", "environments", "settings", "logs"]);
});
