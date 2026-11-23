// The settings page's draft configuration: the form becomes the configuration
// a save writes. Pure, so `node --test` can check the coercion and the rules
// without a DOM.

/** A deep copy: the form edits a draft, never the snapshot it came from. */
export function draftFrom(config) {
  return JSON.parse(JSON.stringify(config));
}

export function configFrom(form, fallbackPluginDir) {
  const config = JSON.parse(JSON.stringify(form));
  const raw = String(config.timeout_secs).trim();
  if (!/^\d+$/.test(raw)) throw new Error("timeout_secs is not a whole number: " + raw);
  config.timeout_secs = Number(raw);
  const scale = String(config.tray_scale).trim();
  if (!/^\d+(\.\d+)?$/.test(scale) || Number(scale) <= 0) {
    throw new Error("tray_scale must be a positive number: " + scale);
  }
  config.tray_scale = Number(scale);
  config.plugin_dirs = (config.plugin_dirs || []).map((dir) => String(dir).trim()).filter(Boolean);
  if (!config.plugin_dirs.length) {
    const fallback = fallbackPluginDir;
    if (!fallback) throw new Error("at least one plugin directory is required");
    config.plugin_dirs = [fallback];
  }
  config.overrides = (config.overrides || []).filter((over) => String(over.path).trim() !== "");
  // The allowance list is part of the draft: the settings tab revokes entries
  // from it, and an older snapshot does not carry it.
  config.refresh_env_allowed = (config.refresh_env_allowed || [])
    .map((name) => String(name).trim())
    .filter(Boolean);
  // A mapping is a name, so it follows the trimmed one and never says
  // "default": an absent entry already means the default.
  config.plugin_environments = config.plugin_environments || {};
  for (const key of Object.keys(config.plugin_environments)) {
    const value = String(config.plugin_environments[key] || "").trim();
    if (!value || value.toLowerCase() === "default") delete config.plugin_environments[key];
    else config.plugin_environments[key] = value;
  }
  config.environments = (config.environments || []).map((env) => ({
    ...env,
    name: String(env.name || "").trim(),
    // A row whose name was never typed is not a variable; the rest reach the
    // file as the strings the model expects.
    vars: (env.vars || [])
      .map((variable) => ({
        name: String(variable.name || "").trim(),
        value: String(variable.value || "")
      }))
      .filter((variable) => variable.name !== "")
  }));
  const seen = new Set();
  config.environments.forEach((env, index) => {
    const key = env.name.toLowerCase();
    // The first entry is the default and is named `Default` by construction;
    // the page never renames it.
    if (index === 0) {
      if (key !== "default") throw new Error("the first environment must be named \"Default\"");
      seen.add(key);
      return;
    }
    if (!env.name) throw new Error("an environment needs a name");
    if (env.name.length > 64) throw new Error("an environment name is too long: " + env.name);
    if (/\p{Cc}/u.test(env.name)) throw new Error("an environment name must not contain control characters: " + env.name);
    if (key === "default") throw new Error("\"Default\" is a reserved environment name");
    if (seen.has(key)) throw new Error("environment names must be unique: " + env.name);
    seen.add(key);
  });
  return config;
}
