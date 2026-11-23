// Formatting for the settings page: seconds, ages, parameters and a parsed
// output as text. Pure functions only — no DOM, no state — so `node --test`
// can call them directly.

export function formatInterval(seconds) {
  if (seconds < 1) return Math.max(1, Math.round(seconds * 1000)) + "ms";
  return formatDuration(Math.round(seconds));
}

export function formatDuration(seconds) {
  const total = Math.max(0, Math.round(seconds));
  if (total < 60) return total + "s";
  if (total < 3600) {
    const rest = total % 60;
    return rest ? Math.floor(total / 60) + "m" + rest + "s" : Math.floor(total / 60) + "m";
  }
  const minutes = Math.floor((total % 3600) / 60);
  return minutes ? Math.floor(total / 3600) + "h" + minutes + "m" : Math.floor(total / 3600) + "h";
}

export function formatAge(ms) {
  if (!ms) return "never";
  return formatDuration((Date.now() - ms) / 1000) + " ago";
}

export function formatUntil(ms) {
  if (!ms) return "not scheduled";
  return "in " + formatDuration((ms - Date.now()) / 1000);
}

export function formatLog(entry) {
  return entry.time + " " + String(entry.level) + " " + entry.target + " " + entry.message;
}

export function matches(filter, line) {
  return !filter || line.toLowerCase().includes(filter.toLowerCase());
}

export function metadataTitle(plugin) {
  return plugin.metadata.title || plugin.name;
}

export function formatParam(value) {
  return typeof value === "string" ? value : JSON.stringify(value);
}

export function paramsText(params) {
  return Object.keys(params || {}).sort().map((key) => key + "=" + formatParam(params[key]))
    .join(" ");
}

export function lineText(line) {
  const params = paramsText(line.params);
  return params ? line.title + " | " + params : line.title;
}

export function outputTree(output) {
  if (!output) return "No parsed output";
  const lines = (output.header || []).map((line) => "header: " + lineText(line));
  const walk = (items, depth) => {
    for (const item of items || []) {
      const pad = "  ".repeat(depth);
      if (item.separator) lines.push(pad + "---");
      else if (item.line) lines.push(pad + lineText(item.line));
      if (item.children) walk(item.children, depth + 1);
    }
  };
  walk(output.body, 0);
  return lines.length ? lines.join("\n") : "no lines";
}
