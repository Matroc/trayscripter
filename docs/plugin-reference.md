# Plugin reference

For plugin authors: every line a SwiftBar, xbar or BitBar plugin may write, every metadata tag it may carry, and what this program does with each one.
Commands, tags and parameters are cited to the source file that reads them, so a behaviour that surprises you can be checked rather than guessed.

The documents that answer the neighbouring questions are [the user guide](user-guide.md) (the settings a person changes), [the feature matrix](feature-matrix.md) (which renderer and platform honour a feature) and [the environments guide](environments.md) (where a script runs). The survey of the two upstream plugin collections is [the compatibility report](plugin-compatibility.md).

## How output becomes a menu

A plugin is a program. This program runs it, reads its standard output and turns that text into a menu. The parser is `src/parse.rs`.

The output is split at the first line that trims to `---` (`src/parse.rs`):

- **Before the separator** are *header* lines. The first is the tray item; any further header lines are extra states of that item, shown in rotation. A header line without `dropdown=false` also appears as the first row of the menu, so a plugin that prints only one header line shows it twice — once in the menu bar, once at the top of the dropdown. The states rotate every five seconds (`src/app.rs`, `src/scheduler.rs`).
- **After the separator** are *body* lines: one menu row per line, in order. A body line that trims to `---` is a separator row (`src/parse.rs`).

Each line is `text | key=value key=value`. Everything before the first `|` is the row's text; the rest is parameters (`src/parse.rs`). Keys are lower-cased, so `templateImage=` and `templateimage=` are the same key (`src/parse.rs`). A value may be quoted with `"` or `'`; inside quotes a space does not end the value (`src/parse.rs`). When a key appears twice on one line the later value wins, because parameters are a map (`src/model.rs`). A parameter with no `=` is a diagnostic and parsing stops at it (`src/parse.rs`).

A leading `--` on a body line nests the row inside the row above; two dashes per level (`src/parse.rs`). An indentation jump of more than one level is reported as a diagnostic (`src/parse.rs`). `dropdown=false` on a body row hides that row and its subtree (`src/parse.rs`).

```sh
#!/bin/sh
cat <<'EOF'
:gear: Build status
:gear.fill: Build status | dropdown=false
---
Header row | bash=echo param1=header terminal=false
---
Submenu
-- Child | bash=echo param1=child terminal=false
---- Grandchild | bash=echo param1=grandchild terminal=false
EOF
```

The tray item the first line produces is a small bitmap, drawn here by `trayscripter --render-tray testdata/manual/overview.1m.sh` at twice its tray size:

![The tray item of the overview fixture: a gear symbol followed by the word Overview](images/tray-icon.png)

A run that fails — a non-zero exit status or a timeout — produces no rows and no tray item: the plugin disappears from the tray until a run succeeds, and the failure is named in the `trayscripter` → `Plugins` submenu (with an error icon) and in the configuration window (`src/tray/mod.rs`, `update`).

A plugin without a `---` line has only header lines, hence a tray item and no rows. A plugin whose first line is `---` has an empty header: the tray item then falls back to a generic icon and the rows are what the menu shows (`src/tray/mod.rs`).

![A plugin menu: the header row with its gear symbol, a header row, a checked row, a disabled row, a submenu, then Refresh, Disable and Last updated](images/menu-overview.png)

That document is the menu `testdata/manual/overview.1m.sh` produces: the first
header line at the top, then the body rows in order.

A refresh replaces the previous output. A child that stays alive and writes frames separated by `~~~` lines is a *streamable* plugin (`src/stream.rs`); it is described under [streamable plugins](#streamable-plugins).

`--dump <plugin>` prints the parsed output as JSON without a tray (`src/cli.rs`), which is the fastest way to see how a line was understood.

## Metadata

Metadata lives in the script text, in tags shaped `<prefix.name>value</prefix.name>`. Three prefixes are accepted and mean the same thing: `xbar`, `swiftbar` and `trayscripter` (`src/metadata.rs`). Tag names are lower-cased (`src/metadata.rs`). A tag whose name the parser does not know is ignored (`src/metadata.rs`), so a plugin written for another host still runs.

Only the first 256 KiB of a file are read for metadata (`src/plugin.rs`), which is why the tags belong in the first comment block. `--dump` reports the parsed values (`src/cli.rs`).

<!-- generated:tags -->
| tag | what it does |
|---|---|
| `<title>` | The display name; shown beside the plugin in the settings page. |
| `<author>` | The author's name. |
| `<author.github>` | The author's GitHub handle. |
| `<version>` | The plugin's version. |
| `<desc>` | One sentence about what the plugin shows. |
| `<image>` | A picture for the plugin list. |
| `<dependencies>` | What the plugin needs, for the reader's information. |
| `<abouturl>` | A page about the plugin. |
| `<var>` | A variable the plugin reads, with its default. |
| `<schedule>` | Cron expressions that decide when the plugin runs. |
| `<type>` | `streamable` keeps the plugin running and reads frames. |
| `<environment>` | The environment the plugin runs in, as an entry name. |
| `<hideruninterminal>` | Hides the run-in-terminal row. |
| `<hideabout>` | Hides the About row. |
| `<hidelastupdated>` | Hides the last-updated row. |
| `<hidedisableplugin>` | Hides the disable row. |
| `<hideswiftbar>` | Hides the trayscripter row. |
| `<droptypes>` | The item types a plugin accepts as drops; this tray exposes no drop target. |
| `<runinbash>` | Runs the plugin through bash instead of the interpreter its shebang names. |
| `<refreshonopen>` | Runs the plugin each time its menu opens. |
| `<refreshdelay>` | Seconds to keep a menu readable before a refresh that is already due. |
| `<collapseonclose>` | Folds a submenu again when the menu closes. |
| `<persistentwebview>` | Keeps a `webview=true` window open when the menu closes. |
| `<usetrailingstreamseparator>` | Treats `--` at the end of a stream frame as a separator. |
| `<alwaysvisible>` | Keeps the item visible while the plugin has no header line. |
<!-- /generated:tags -->

### `title`

```
<xbar.title>Weather</xbar.title>
```

The display name in the plugin's About row — `About Weather` — and in the Status pane of the settings window (`src/menu/mod.rs`, `src/settings.rs`). Empty means the row falls back to the plugin's file name.

### `version`

```
<swiftbar.version>1.2</swiftbar.version>
```

A string shown in the Status pane and the log line the About row writes (`src/settings.rs`, `src/app.rs`). It is recorded, never compared: no version check exists.

### `author`

```
<xbar.author>Ada Lovelace</xbar.author>
```

Author text for the Info and Status panes (`src/settings.rs`). No row in the menu draws it.

### `author.github`

```
<xbar.author.github>adal</xbar.author.github>
```

A GitHub handle, reported by the dump and the settings snapshot (`src/app.rs`). Nothing links to it.

### `desc`

```
<xbar.desc>Current weather for one city.</xbar.desc>
```

The description in the Info pane and the About log line (`src/settings.rs`).

### `image`

```
<xbar.image>https://example.com/icon.png</xbar.image>
```

A picture reference, reported by the dump and the settings snapshot (`src/app.rs`). No menu row, About panel or tray item draws it; a row's picture is `image=` (see [the line parameters](#line-parameters)).

### `dependencies`

```
<xbar.dependencies>curl,jq</xbar.dependencies>
```

Free text listing what the plugin calls, shown in the Info pane (`src/settings.rs`). Nothing checks or installs it.

### `abouturl`

```
<xbar.abouturl>https://example.com/weather</xbar.abouturl>
```

The URL the About row opens; when it is empty the About click writes title, version and description to the log instead (`src/app.rs`).

### `schedule`

```
<swiftbar.schedule>0 */2 * * *</swiftbar.schedule>
```

Cron alternatives that replace the file-name interval for scheduling, separated by `|` (`src/scheduler.rs`, `src/cron.rs`). The syntax and precedence are in [schedules](#schedules).

### `type`

```
<swiftbar.type>streamable</swiftbar.type>
```

`streamable` makes the plugin a long-lived child whose `~~~`-separated frames replace its output (`src/app.rs`, `src/stream.rs`). Any other value, and no tag at all, means the plugin is run once per refresh.

### `environment`

```
<swiftbar.environment>[GREETING=Hello, STYLE:plain]</swiftbar.environment>
```

Variables exported into the plugin's environment for every run (`src/metadata.rs`, `src/runner.rs`). The value is a comma-separated list; each item is split at its first `=` or `:`, surrounding brackets are optional, and a key without a separator is skipped (`src/metadata.rs`). These values sit above the built-in set but do not override a name the environment table or a refresh URL already defined (`src/runner.rs`).

### `var`

```
<xbar.var>string(GREETING="Hello"): Who to greet.</xbar.var>
<xbar.var>number(COUNT="2"): How many rows.</xbar.var>
<xbar.var>boolean(LOUD="false"): Shout it.</xbar.var>
<xbar.var>select(STYLE="plain"): How to write it. [plain, upper, reversed]</xbar.var>
```

A declared user variable. The kind is `string`, `number`, `boolean` or `select`; the name and quoted default follow in parentheses; the text after the closing parenthesis, up to the next `):`, is the description. A `select` may end its description with `[option, option]` (`src/metadata.rs`). Values live in the variables file, which is created from the defaults on demand (`src/metadata.rs`). See [variables](#variables).

### `runinbash`

```
<swiftbar.runInBash>false</swiftbar.runInBash>
```

Booleans accept `true`/`1`/`yes` and `false`/`0`/`no` (`src/metadata.rs`). `true`, the default, runs the script under the login shell named by the environment; `false` uses the script's own shebang (`src/runner.rs`, `ARCHITECTURE.md`, *Interpreter*). The interpreter choice is environment behaviour, described in [the environments guide](environments.md).

### `refreshonopen`

```
<swiftbar.refreshOnOpen>true</swiftbar.refreshOnOpen>
```

Re-runs the plugin when its menu opens, before the rows the host is about to draw (`src/app.rs`). The run's refresh reason is `MenuOpen` (`src/scheduler.rs`).

### `refreshrunningstreamable`

```
<trayscripter.refreshRunningStreamable>true</trayscripter.refreshRunningStreamable>
```

Restarts a running streamable plugin at its interval instead of leaving it
running until it ends (`src/scheduler.rs`, `src/host/mod.rs`). Without the tag
a running stream only ends when its script exits; with it, the schedule keeps
running under the stream, a due refresh or a manual refresh cancels the current
child (SIGTERM, then SIGKILL after the grace) and the new run starts once the
old stream reports its end. The plugin's own menu also gains a `Last frame`
row once a frame has arrived.

### `refreshdelay`

```
<swiftbar.refreshDelay>30</swiftbar.refreshDelay>
```

Seconds a due refresh is postponed when the menu opens, so the menu is not replaced while it is being read (`src/app.rs`, `src/scheduler.rs`). Accepted range is 1 to 86400; zero or a value beyond that, and anything that is not a whole number, is logged and ignored (`src/metadata.rs`). A cron schedule is never postponed (`src/app.rs`).

### `collapseonclose`

```
<swiftbar.collapseOnClose>true</swiftbar.collapseOnClose>
```

Parsed and reported in the Info pane and the dump (`src/settings.rs`, `src/cli.rs`). No renderer acts on it: submenu open state is kept per menu id while the menu is open and is not persisted across menus (`src/app.rs`).

### `persistentwebview`

```
<swiftbar.persistentWebView>true</swiftbar.persistentWebView>
```

A `webview=true` row whose URL and zoom match an already-open document reuses that window instead of opening another (`src/app.rs`). Without the tag every click creates a fresh document.

### `usetrailingstreamseparator`

```
<swiftbar.useTrailingStreamSeparator>true</swiftbar.useTrailingStreamSeparator>
```

Parsed and reported (`src/cli.rs`). The stream framer always needs a `~~~` line between frames, so the tag changes nothing (`src/stream.rs`).

### `alwaysvisible`

```
<xbar.alwaysVisible>true</xbar.alwaysVisible>
```

Parsed and reported in the Info pane and the dump (`src/settings.rs`, `src/cli.rs`). No renderer reads it, so it hides nothing and pins nothing; see [what is not implemented](#what-is-not-implemented).

### `droptypes`

```
<xbar.droptypes>public.png, public.file-url</xbar.droptypes>
```

A comma- or whitespace-separated list of drop types (`src/metadata.rs`). The tray exposes no drop target, so the list is reported and logged as having no effect (`src/menu/mod.rs`).

### `hideabout`

```
<swiftbar.hideAbout>true</swiftbar.hideAbout>
```

Omits the `About …` row from the plugin's menu (`src/menu/mod.rs`).

### `hideruninterminal`

```
<swiftbar.hideRunInTerminal>true</swiftbar.hideRunInTerminal>
```

Parsed and reported in the dump (`src/cli.rs`). No row of this program's making corresponds to it, so it hides nothing.

### `hidelastupdated`

```
<swiftbar.hideLastUpdated>true</swiftbar.hideLastUpdated>
```

Omits the `Last updated …` row (`src/menu/mod.rs`).

### `hidedisableplugin`

```
<swiftbar.hideDisablePlugin>false</swiftbar.hideDisablePlugin>
```

Controls the `Disable <name>` row under `trayscripter` → `Plugins` →
`<plugin>` (`src/menu/mod.rs`). The row is hidden by default; `false` shows it.

### `hideswiftbar`

```
<swiftbar.hideSwiftBar>true</swiftbar.hideSwiftBar>
```

Parsed and reported in the dump (`src/cli.rs`). This program has no SwiftBar menu to hide, so it hides nothing.

### `about`

```
<xbar.about>Long text</xbar.about>
```

Not parsed. An unknown tag is ignored (`src/metadata.rs`), so the text reaches no pane.

### `category`

```
<xbar.category>Weather</xbar.category>
```

Not parsed; ignored. Categories belong to the upstream plugin repository, not to the host.

### `dependancies`

```
<xbar.dependancies>jq</xbar.dependancies>
```

Not parsed — the accepted spelling is `dependencies` (`src/metadata.rs`).

### `dependencies.npm`

```
<xbar.dependencies.npm>axios</xbar.dependencies.npm>
```

Not parsed; ignored. Nothing here installs packages.

### `refreshTime`

```
<xbar.refreshTime>60</xbar.refreshTime>
```

Not parsed; ignored. The refresh cadence comes from the file-name interval and `<swiftbar.schedule>` (`src/scheduler.rs`).

### `refresh`

```
<xbar.refresh>true</xbar.refresh>
```

Not parsed; ignored. `refresh=` on a row is the implemented form (see [`refresh`](#refresh)).

### `url`

```
<xbar.url>https://example.com</xbar.url>
```

Not parsed; ignored. The About link is `abouturl` (`src/metadata.rs`).

## Line parameters

Every key below is a `key=value` item after the `|` on an output line. The first table is the index; the subsections give the syntax, an example and the renderers that honour the key. Which platform column a renderer fills is in [the feature matrix](feature-matrix.md); this section does not repeat it.

<!-- generated:params -->
| parameter | kind | honoured by | what it does |
|---|---|---|---|
| `param` | text | every renderer | `param1`…`paramN` are passed to a `bash=`/`shell=` action in numeric order; `param0` is not passed. |
| `color` | colour | every renderer | Text colour: `red`, `#ff0000`, `rgba(255,0,0,1)` or the platform's own colour space. |
| `href` | text | every renderer | Activates a URL instead of running an action; `trayscripter://` links run inside the tray. |
| `refresh` | true/false | every renderer | Re-runs the plugin after this row's action. |
| `terminal` | true/false | every renderer | Runs the action in a terminal window through the presentation templates. |
| `bash` | text | every renderer | Runs a shell command as this row's action; `shell=` is the alias. |
| `size` | points | every renderer | Font size for this row, in points. |
| `image` | picture | every renderer | A picture for this row: a path, a `file://` URI, a `data:` URI or bare base64. |
| `width` | pixels | every renderer | The picture's width in pixels, with `height`; both are needed to size it. |
| `height` | pixels | every renderer | The picture's height in pixels, with `width`. |
| `badge` | text | every renderer | A short marker drawn beside the text. |
| `templateimage` | picture | every renderer | A picture drawn in the theme's text colour, for light and dark bars alike. |
| `font` | text | rich only | A font family or a full `CSS` font declaration; only the rich renderer draws it. |
| `dropdown` | true/false | every renderer | `false` hides this row's submenu. |
| `length` | number | every renderer | Truncates the text to this many characters. |
| `alternate` | true/false | every renderer | Shows this row only while the Option key is held. |
| `trim` | true/false | every renderer | Trims the whitespace around the text. |
| `shell` | text | every renderer | The alias of `bash=`. |
| `disabled` | true/false | every renderer | Draws the row greyed out; it cannot be activated. |
| `key` | text | every renderer | A keyboard shortcut for the row, such as `cmd+shift+r`. |
| `ansi` | true/false | every renderer | Reads ANSI escape sequences in the text as colours and emphasis. |
| `emojize` | true/false | every renderer | Replaces `:shortcode:` tokens in the text with their emoji. |
| `checked` | true/false | every renderer | Draws a checkmark in the icon column. |
| `sfimage` | text | every renderer | An SF Symbol name, resolved to a bundled glyph; `sfsize`, `sfcolor` and `sfconfig` style it. |
| `sfcolor` | colour | every renderer | The colour of an `sfimage=` glyph. |
| `sfsize` | pixels | every renderer | The size of an `sfimage=` glyph. |
| `sfvalue` | number | every renderer | How full a variable-value `sfimage=` glyph is drawn, from 0 to 1. |
| `sfconfig` | text | every renderer | A palette for a multicolour `sfimage=` glyph: `palette=red,green,tertiaryLabel`. |
| `stdin` | text | every renderer | Sends a line to a streamable plugin's process (`text | stdin=send`). |
| `webview` | text | every renderer | Opens a URL in the plugin's own window instead of the desktop's opener. |
| `webvieww` | pixels | every renderer | That window's width, in points. |
| `webviewh` | pixels | every renderer | That window's height, in points. |
| `zoom` | number | every renderer | The zoom a `webview=` window and the rich page use. |
| `md` | text | every renderer | Markdown emphasis in the text; off unless `md=true` is written. |
| `symbolize` | true/false | every renderer | Whether `:name:` tokens become symbols. |
| `fold` | true/false | every renderer | Draws the submenu folded into its parent's column. |
| `alwaysvisible` | true/false | every renderer | Keeps the row visible where a menu would hide it (Linux). |
| `droptypes` | text | every renderer | The types this row accepts as a drop target. |
| `shortcut` | text | every renderer | The alias of `key=`. |
| `tooltip` | text | every renderer | The hover text; on a compact tray item the line's own text is the default. |
| `sfcolorN` | colour | rich and native menus | A palette entry for a multicolour `sfimage=` glyph. |
| `param1`…`paramN` | text | every renderer | Passed to a `bash=`/`shell=` action in numeric order. |
<!-- /generated:params -->

**Action**

### `href`

Syntax: `text | href=URL`.

```
Open the dashboard | href=https://example.com/dashboard
```

The row's click opens the URL. A `trayscripter://` URL is run inside the tray instead of through the operating system (`src/menu/action.rs`). `href=.` or an empty value is not an action (`src/menu/action.rs`). A row with `href` and `webview=true` opens the embedded window instead of the browser (`src/menu/action.rs`).

### `bash`

Syntax: `text | bash=COMMAND [param1=… param2=…]`.

```
Run a command | bash=echo param1=hello param2=world terminal=false
```

The command is run through the configured environment when the row is clicked, with the numbered arguments appended in numeric order (`src/menu/action.rs`, `src/model.rs`). The command text is one shell command; it is not a script file. `bash` wins when both `bash` and `shell` appear (`src/menu/action.rs`). Running it in a terminal is controlled by `terminal=`.

### `shell`

Syntax: `text | shell=COMMAND`.

```
Say hello | shell="printf 'hello\n'" terminal=false
```

The same action as `bash`, accepted so plugins written for either host work (`src/menu/action.rs`). `shell` is only consulted when `bash` is absent.

### `stdin`

Syntax: `text | stdin=TEXT`.

```
Send | stdin=ping
```

Writes `TEXT` and a newline into the standard input of a running streamable plugin (`src/menu/action.rs`). It does nothing for a plugin that is not streaming, which the log reports once per click. A value ending in a newline is not given a second one (`src/menu/action.rs`).

### `refresh`

Syntax: `text | refresh=true`.

```
Refresh this plugin | refresh=true
```

Re-runs the plugin after the row's other actions have settled (`src/menu/action.rs`). The action list is executed in order — webview, `href`, `bash`/`shell`, `stdin`, refresh — and a refresh that follows an external action waits half a second first (`src/menu/action.rs`).

### `terminal`

Syntax: `text | bash=COMMAND terminal=false`.

```
In a terminal | bash=echo param1=terminal terminal=true
```

Whether a `bash=`/`shell=` action opens in the configured terminal window (`true`, the default) or runs without one (`false`) (`src/menu/action.rs`). Which window a terminal action uses is the presentation layer, described in [the environments guide](environments.md).

### `webview`

Syntax: `text | webview=true href=URL [webvieww=W] [webviewh=H] [zoom=Z]`.

```
Embedded page | webview=true webvieww=420 webviewh=260 href="data:text/html,<h1>Hello</h1>"
```

Opens the `href` in an embedded window instead of the browser (`src/webview.rs`). Only `http://`, `https://`, `data:` and `file:` URLs are accepted (`src/webview.rs`). Without a usable URL the parameter is ignored and the plain `href` action applies.

### `webvieww`

Syntax: `text | webview=true href=URL webvieww=640`.

```
Wide page | webview=true webvieww=640 href=https://example.com
```

The embedded window's width in points; the default is 500 (`src/webview.rs`). A value that is not a positive integer is ignored.

### `webviewh`

Syntax: `text | webview=true href=URL webviewh=200`.

```
Short page | webview=true webviewh=200 href=https://example.com
```

The embedded window's height in points; the default is 400 (`src/webview.rs`).

### `zoom`

Syntax: `text | webview=true href=URL zoom=1.25`.

```
Zoomed page | webview=true zoom=50% href=https://example.com
```

The embedded page's zoom factor. A percentage (`50%`), a fraction (`0.5`) and a plain factor (`1.25`) are accepted; an unparsable value or one that is not positive becomes 1.0 (`src/webview.rs`).

**Styling**

### `color`

Syntax: `text | color=COLOUR` or `color=LIGHT,DARK`.

```
Coloured | color=#ff8800
Theme aware | color=#000000,#ffffff
```

The row's text colour in the rich renderer (`src/menu/html.rs`). The grammar is a hex literal of 3, 4, 6 or 8 digits, an `rgb(…)`/`rgba(…)`/`hsl(…)` function, or a CSS colour name; two values split at the first comma outside parentheses are chosen by the current theme (`src/menu/html.rs`). A value that is not a colour is dropped, and a malformed value does not by itself force the rich renderer (`src/menu/mod.rs`).

### `font`

Syntax: `text | font="Family, Family Two"`.

```
Typed | font="SF Mono, Menlo"
```

The row's font family list (`src/menu/html.rs`). Accepted characters are letters, digits, spaces, `-`, `_` and `,`, up to 128 of them; a value with a quote, semicolon or `url(` is dropped (`src/menu/html.rs`).

### `size`

Syntax: `text | size=14`.

```
Bigger | size=14
```

The row's font size in pixels (`src/menu/html.rs`).

### `sfcolor`

Syntax: `text | sfcolor=COLOUR`.

```
:bell.fill: Symbol colour | sfcolor=#00aaff
```

Paints the row's leading symbol with that colour in the rich renderer (`src/menu/html.rs`); a native renderer may only tint it with the theme colour, as [the feature matrix](feature-matrix.md) records per platform. `sfcolor` also colours inline symbols that have no `sfcolorN` of their own (`src/menu/html.rs`).

### `sfcolorN`

Syntax: `text | sfcolor1=COLOUR sfcolor2=COLOUR …`.

```
:bell: one :gear: two | sfcolor1=#ff0000 sfcolor2=#00ff00
```

The colour of the *N*-th inline symbol on the line, counted from 1 in the order the symbols appear (`src/menu/mod.rs`, `src/menu/html.rs`). A missing entry falls back to `sfcolor`, then `color`, then the theme's text colour.

### `sfconfig`

Syntax: `text | sfconfig=BASE64`.

```
:gear: Gradient | sfconfig=eyJjb2xvcnMiOiBbIiNmZjAwMDAiLCAiIzAwZmYwMCJdLCAic2NhbGUiOiAibGFyZ2UifQ==
```

The value is standard base64 over a JSON object. `colors`, an array of colours, paints the leading symbol with a vertical gradient; `scale` takes `small` (0.75), `medium` (1.0) or `large` (1.5) and resizes the symbol's box (`src/menu/mod.rs`). A malformed payload is a diagnostic in the output and otherwise leaves the symbol unpainted (`src/parse.rs`).

### `sfvalue`

Syntax: `text | sfvalue=0.4`.

```
:gear: Partial fill | sfvalue=0.4
```

How much of the leading symbol the `sfconfig` gradient fills, from 0.0 to 1.0; a value outside the range is clamped (`src/menu/mod.rs`). A non-numeric value is a diagnostic (`src/parse.rs`).

### `md`

Syntax: `text | md=true`.

```
Markdown **bold** *italic* `code` | md=true
```

Interprets `**bold**`, `*italic*` (or `_italic_`) and `` `code` `` in the row text (`src/parse.rs`). Unmatched markers stay literal.

### `ansi`

Syntax: `text | ansi=true` with escape sequences in the text.

```
ANSI red | ansi=true
```

Reads SGR escape sequences: bold, italic, underline, the 16-colour foreground codes and the `38;5;n` and `38;2;r;g;b` colour forms (`src/parse.rs`). Other sequences are ignored. The bytes are literal escape characters, so a shell should use `printf`, not a quoted `echo`.

### `emojize`

Syntax: `text | emojize=false`.

```
Party :tada: | emojize=false
```

Whether `:shortcode:` tokens are replaced by their emoji (`true`, the default) (`src/parse.rs`). An unknown shortcode stays as written. `symbolize` resolves its tokens first, so an emoji shortcode that is also a symbol name becomes the symbol.

### `symbolize`

Syntax: `text | symbolize=false`.

```
:gear: Settings | symbolize=false
```

Whether `:name:` tokens become symbols (`true`, the default) (`src/parse.rs`). The first token that resolves becomes the row's leading icon and is removed from the text; later ones stay inline (`src/parse.rs`). A token that resolves to neither a bundled glyph nor an alias stays literal (`src/parse.rs`). `:name.fill:` selects the filled variant (`src/icons.rs`).

### `length`

Syntax: `text | length=22`.

```
A row title long enough to be cut | length=22
```

Keeps at most that many text characters, then appends an ellipsis; a symbol counts as no character. When the line has no `tooltip`, the full text is put there so the cut text remains reachable (`src/parse.rs`). A negative or non-integer value is a diagnostic (`src/parse.rs`).

### `trim`

Syntax: `text | trim=false`.

```
  Spaced  | trim=false
```

Whether leading and trailing whitespace is removed from the row text (`true`, the default) (`src/parse.rs`).

### `badge`

Syntax: `text | badge=NEW`.

```
Badge | badge=NEW
```

Draws a small pill at the end of the row (`src/menu/html.rs`).

### `tooltip`

Syntax: `text | tooltip="What this row does"`.

```
Hover me | tooltip="A tooltip forces the rich menu"
```

The row's hover text (`src/menu/html.rs`). On a header line it is also the tray item's tooltip (`src/tray/mod.rs`). On Windows a tooltip is cut at 128 UTF-16 units, as [the feature matrix](feature-matrix.md) records.

### `scale`

Syntax: `text | scale=2`.

```
Invented key | scale=2
```

Not a host parameter: no code reads it, so it is ignored along with every other unknown key. The survey found it in plugins that use it inside submenu lines (`docs/plugin-compatibility.md`, §5.1). A symbol's size is `sfsize` or `sfconfig`'s `scale` (see [`sfsize`](#sfsize)).

**Pictures**

![A menu with an SVG chart, a red thermometer symbol and a raster dot](images/menu-images.png)

`testdata/manual/images.1m.sh` renders those three forms: an SVG file with a
`width`/`height` box on a row of its own (no title, so it spans the menu), an
`sfimage` symbol tinted with `sfcolor`, and a PNG file with no box of its own.

### `image`

Syntax: `text | image=SOURCE [width=W height=H]`.

```
Raster | image=assets/dot.png
Chart | image=data:image/png;base64,iVBORw0…
```

The row's picture. `SOURCE` may be a `data:` URI, bare base64, a `file:` URL, an absolute path, or a path relative to the plugin's working directory — for a package, its directory; for a single file, the file's directory (`src/icons.rs`, `src/menu/mod.rs`). A `file:` value is read as a URL, so its path is percent-decoded (`%20` is a space) and its spelling is the platform's: `file:///home/me/dot.png` on Unix, `file:///C:/Users/me/dot.png` for a drive and `file://server/share/dot.png` for a share on Windows. SVG is recognised by its content, not its extension (`src/icons.rs`). A file larger than 8 MiB is refused (`src/icons.rs`). Precedence is `templateimage` → `image` → `sfimage` → the `:symbol:` span (`src/menu/mod.rs`). A picture the renderer cannot decode is logged as `cannot decode menu image: …` and the row keeps its text.

### `templateimage`

Syntax: `text | templateimage=SOURCE`.

```
Template icon | templateimage=assets/icon.png
```

The same input forms as `image`, with the picture treated as a template: it is pre-tinted for the theme (`src/menu/mod.rs`). It wins over `image` when both appear.

### `sfimage`

Syntax: `text | sfimage=NAME`.

```
Thermo | sfimage=thermometer.high sfcolor=red
```

An SF Symbol name resolved to a bundled glyph: the SF table in `src/icons.rs` first, then the same lookup `:symbol:` tokens use, so `gear`, `bell.fill` and the corpus names all resolve (`src/icons.rs`). A name with no glyph is a diagnostic (`sfimage: … has no glyph`) and the row stays text-only (`src/parse.rs`). The name is case-insensitive. `sfsize` sets its size, `sfcolor`/`sfconfig` its paint.

### `sfsize`

Syntax: `text | sfimage=NAME sfsize=24`.

```
Big thermo | sfimage=thermometer.high sfsize=24
```

The leading symbol's size in pixels (`src/menu/mod.rs`). Without it the symbol is rasterised at the tray icon size, or 18 × the menu scale in the rich renderer (`src/menu/mod.rs`, `src/menu/html.rs`). A value that is not a positive number is a diagnostic (`src/parse.rs`).

### `width`

Syntax: `text | image=SOURCE width=120 height=40`.

```
Boxed | image=assets/chart.png width=120 height=40
```

Half of an explicit picture box. Both `width` and `height` must be present; each must be a whole number from 1 to 1024 (`src/menu/mod.rs`). One without the other is the diagnostic `width and height size an image together` and neither is used (`src/parse.rs`). With a box, the picture is drawn at exactly that size; without one, the `.icon` rules apply (`src/menu/html.rs`).

### `height`

Syntax: `text | image=SOURCE height=40 width=120`.

```
Graph | image=assets/chart.svg width=120 height=40 bash=true terminal=false
```

The other half of the box; see [`width`](#width). The pair applies to any picture form, including SVG, and to `sfimage` rows (`src/menu/mod.rs`). The numbers are the page's own pixels: the rich menu draws the picture at that size on screen whatever the device scale. A row whose title is empty is its picture alone and spans the full width of the menu. `height` without `width` sizes nothing: the parser reports `width and height size an image together` and the row keeps the default box.

**State**

### `checked`

Syntax: `text | checked=true`.

```
Checked row | bash=true checked=true terminal=false
```

Draws a check mark in the row's leading column (`src/menu/html.rs`, `src/menu/mod.rs`). It does not toggle itself: the plugin decides the value on its next refresh.

### `disabled`

Syntax: `text | disabled=true`.

```
Disabled row | bash=true disabled=true terminal=false
```

Dims the row and stops its actions from running (`src/menu/mod.rs`). `checked` and `disabled` do not by themselves force the rich renderer (`src/menu/mod.rs`).

### `alternate`

Syntax: `text | alternate=true`.

```
Base row | bash=true terminal=false
Alternate row | alternate=true bash=true terminal=false
```

In the rich renderer the row is shown only while Option/Alt is held, and while it is shown the row above it is hidden (`src/menu/mod.rs`). It forces the rich renderer (`src/menu/mod.rs`).

### `fold`

Syntax: `Submenu | fold=true`.

```
Folded group | fold=true
-- Folded child | bash=true terminal=false
```

A submenu whose children expand in place inside the parent panel instead of opening a panel of their own (`src/menu/html.rs`). It forces the rich renderer (`src/menu/mod.rs`).

### `dropdown`

Syntax: `text | dropdown=false`.

```
Second state | dropdown=false
Hidden row | dropdown=false
```

On a body row, hides the row and its children (`src/parse.rs`). On a header line after the first, keeps that state out of the menu while it remains a tray state (`src/menu/mod.rs`). Default `true` (`src/parse.rs`).

### `alwaysvisible`

Syntax: `text | alwaysvisible=true`.

```
Always visible | alwaysvisible=true bash=true terminal=false
```

Parsed into the row's style (`src/menu/mod.rs`) and read by no renderer: the row behaves as if it were absent. It is the row-level twin of the metadata tag of the same name; both are listed in [what is not implemented](#what-is-not-implemented).

### `key`

Syntax: `text | key=ctrl+alt+t [bash=…]`.

```
Shortcut | key=ctrl+k bash=echo param1=shortcut terminal=false
```

A menu accelerator, drawn in the row and handled by the native menu (`src/menu/mod.rs`). Modifiers are `cmd`/`command`/`super`, `ctrl`/`control`, `alt`/`option` and `shift`, in any order, followed by one key name; an unknown modifier or an empty key yields no accelerator (`src/menu/mod.rs`). The rich renderer matches the same chord in the page, so a chord the page can spell still works where the host's menu ignores it (`src/menu/mod.rs`). Platform behaviour is in [the feature matrix](feature-matrix.md).

### `shortcut`

Syntax: `text | shortcut=ctrl+alt+t [bash=…]`.

```
Global | shortcut=ctrl+alt+g bash=echo param1=global terminal=false
```

A global hotkey that performs the row's action whether or not the menu is open (`src/menu/mod.rs`, `src/hotkey.rs`). The chord is parsed by the same grammar as `key`, normalised so modifier order and case do not matter (`src/hotkey.rs`), and registered with the platform. On Wayland the chord is requested from the desktop portal instead of grabbed (`src/hotkey.rs`). A row needs an action for the shortcut to have something to run (`src/menu/mod.rs`). A duplicate chord replaces the earlier one and is logged (`src/menu/mod.rs`).

### `droptypes`

Syntax: `text | droptypes=public.png`.

```
Not a row parameter | droptypes=public.png
```

Accepted, with the log line `droptypes is a metadata tag, not a row parameter` (`src/menu/mod.rs`). Drop types belong in the metadata tag, and the tray exposes no drop target, so neither form has an effect.

**Arguments**

### `param*`

Syntax: `text | bash=COMMAND param1=… param2=…`.

```
Run | bash=echo param1=hello param2=world terminal=false
```

`param1` through `paramN` are appended to the `bash=`/`shell=` command in numeric order, whatever order the line wrote them in (`src/model.rs`, `src/menu/action.rs`). `param0` is not passed: the numbered family this program reads starts at 1. A parameter name that begins with `param` but is not followed by digits is ignored. Values are single arguments; the launcher quotes them for the shell it writes.

## Where a plugin lives

A plugin directory is read one level deep, and the tray shows only what the name declares as a plugin. Everything else in the folder is an asset a plugin may read — a picture for `image=`, a document, a helper script, a folder of assets.

| Entry | Is it a plugin? |
|---|---|
| `weather.1m.sh`, `weather.sh` | yes — a `sh` extension (`src/plugin.rs`, `PLUGIN_EXTENSIONS`) |
| `talk.applescript` (first line `#!/usr/bin/osascript`) | yes — the shebang; a bare `.applescript` file with no `#!` line is an asset |
| `status.py`, `status.rb`, `status.js`, `status.pl`, `status.php`, `status.swift`, `status.go` | yes when the first line is a `#!` line, which is also what makes them runnable |
| `error.1m`, `no-extension` with a `#!` line | yes — the interpreter is declared in the file |
| `compiled` (no extension, executable) | yes — a compiled or deliberately unnamed plugin |
| `graph.png`, `dot.svg`, `url-links.html`, `notes.md`, `LICENSE`, `data.json`, `quiet.js` (no `#!`) | no — assets |
| `assets/`, `tools/`, any directory without `plugin.*` | no — not read at all; a plugin there is invisible |
| `weather.1h.swiftbar/`, `weather.1h/` with `plugin.*` | yes — a package (below) |

Consequences worth knowing: a `.py` file without a `#!` line is an asset, and it could not run either, because nothing names its interpreter; a helper script beside a plugin is an asset only if it sits in a subdirectory or lacks a plugin name, so a plugin with helpers of its own belongs in a package; and a folder of plugins must be added to `plugin_dirs` itself rather than reached through a parent, since nothing below the first level is scanned (`src/plugin.rs`, `scan_root`). `auto_chmod` only ever makes an accepted plugin executable.

### How the plugin is started

The environment decides where the plugin runs, but never changes what the plugin is: the generated body ends by `exec`ing the plugin's own file (`exec {shebang} {plugin} {args}` by default, `src/platform/mod.rs`). So `$0` is the plugin's file, the working directory is its directory, and a helper beside it is reachable the usual way — `"$(dirname "$0")/tool"` or `./tool` — for a local environment and for any target that received the directory (a container with the directory mounted, a host it was copied to).

Two things break that, both opt-in and documented in [the environments guide](environments.md): an environment that inlines the plugin's text into the body instead of naming the file (`script = "{script_body}"`, the remote-without-transfer recipe), where `$0` is the interpreter; and one that sends the body elsewhere without the directory (`ssh user@host sh -c {script_text}`), where no file beside the plugin exists at all. A plugin that must survive both reads its own directory from `SWIFTBAR_PLUGIN_PATH` or `PACKAGE_DIR` instead of `$0`.

## Packaged plugins

A package is a directory inside a plugin directory. It holds a `plugin.*` entry and whatever files that entry needs. The `.swiftbar` suffix is optional: a directory with a `plugin.*` file is one package with or without it (`src/plugin.rs`).

```
weather.1h.swiftbar/
    plugin.sh
    assets/icon.png
```

The rules, each with its source:

- **Entry.** The lexicographically first non-hidden `plugin.*` regular file is the script that runs (`src/plugin.rs`). `plugin.sh`, `plugin.py` and `plugin` all qualify; `plugin.d/` does not, being a directory.
- **Name and interval.** The directory name is read like a file name: `.disabled` is stripped, a trailing extension is dropped, then trailing interval components are consumed. `weather.1h.swiftbar` is the plugin `weather` with a one-hour interval; `weather.1h` is the same (`src/plugin.rs`). When several intervals appear, the shortest schedules the plugin.
- **Working directory.** The package directory (`src/plugin.rs`). A relative `image=` and a relative file read resolve there.
- **Executable bit.** The entry is made executable when `auto_chmod` is on (`src/plugin.rs`).
- **Nesting.** A package sits in the plugin directory itself; the directories inside it (`assets/`, `lib/`, `bin/`) are its own files and are never discovered as plugins or as packages (`src/plugin.rs`, `scan_root`).
- **Disabling.** The `.disabled` suffix on the directory disables the package; discovery lists it under disabled plugins and the menu offers to re-enable it (`src/plugin.rs`).

A package gets these variables on top of the plugin environment (`src/runner.rs`):

| variable | value |
|---|---|
| `SWIFTBAR_PLUGIN_PACKAGE_PATH` | the package directory |
| `PACKAGE_DIR` | the package directory |
| `PACKAGE_LIB_DIR` | `lib/` inside it |
| `PACKAGE_BIN_DIR` | `bin/` inside it |
| `PACKAGE_ASSETS_DIR` | `assets/` inside it |
| `PACKAGE_RESOURCES_DIR` | `resources/` inside it |

The example fixture is `testdata/plugins/bundle.1h.swiftbar/plugin.sh`; `cargo run -- --dump testdata/plugins/bundle.1h.swiftbar` prints its parsed output.

A package is installed by URL as a `.zip`, by several `src1…srcN` sources, or from the settings page with `Add package…`; each route shows a prompt listing every file, with pictures drawn and non-text files flagged (see [`addplugin`](#addplugin) and [the user guide](user-guide.md)). Archive limits are 256 files, 8 MiB per file and 32 MiB in total (`src/package.rs`).

## Streamable plugins

`<xbar.type>streamable</xbar.type>` starts the plugin once and keeps it alive. The child writes frames; a line that trims to `~~~` ends the current frame (`src/stream.rs`). Each frame is parsed exactly like a full output — header, `---`, body — and replaces the plugin's output without restarting the process (`src/stream.rs`, `src/scheduler.rs`).

Limits: one frame keeps at most 1 MiB and stderr 64 KiB (`src/stream.rs`). A plugin that exits ends the stream; the last frame stays until the next run.

```sh
#!/bin/sh
# <swiftbar.type>streamable</swiftbar.type>
frame() {
  echo ':waveform: Stream'
  echo '---'
  echo "$1 | stdin=send"
  echo '~~~'
}
frame 'First frame'
sleep 4
frame 'Second frame'
while read -r line; do
  frame "Echo: $line"
done
```

The fixture is `testdata/manual/stream.1m.sh`. A row's `stdin=` writes into this child (`src/menu/action.rs`); the `while read` loop is what makes the echo frame appear. `<swiftbar.useTrailingStreamSeparator>` is parsed but changes nothing, because the framer always requires the separator line (see [`usetrailingstreamseparator`](#usetrailingstreamseparator)).

## Schedules

`<swiftbar.schedule>` holds one or more five-field cron expressions separated by `|` (`src/cron.rs`). The fields are minute, hour, day-of-month, month and day-of-week, in that order.

| field | range | accepted forms |
|---|---|---|
| minute | 0–59 | `*`, numbers, lists, ranges, `/step` |
| hour | 0–23 | the same |
| day-of-month | 1–31 | the same, plus `?` |
| month | 1–12 or `JAN`–`DEC` | the same |
| day-of-week | 0–7 or `SUN`–`SAT` | the same; 7 is Sunday |

The Vixie subset is the whole grammar: `*`, `?` in the day fields, numbers, three-letter month and weekday names, comma lists, ranges and `/step` suffixes (`src/cron.rs`). Occurrences are computed in local wall-clock time (`src/cron.rs`, `src/scheduler.rs`).

```sh
#!/bin/sh
# <swiftbar.schedule>0 9-17 * * MON-FRI | 0 0 1 * *</swiftbar.schedule>
echo "Workday check"
```

When a schedule yields an occurrence, that occurrence is the next run; the file-name interval is only the fallback used when no expression produces one, and it is what an operator sees as the plugin's interval (`src/scheduler.rs`). An invalid expression is logged, ignored, and the file-name interval schedules the plugin (`src/scheduler.rs`). `<swiftbar.refreshOnOpen>` adds a run when the menu opens, in addition to the schedule, and `<swiftbar.refreshDelay>` postpones a due refresh while the menu is open — except for a cron schedule, which is a fixed point in time and is never postponed (`src/app.rs`).

## Variables

A plugin declares user variables with `<xbar.var>`, whose syntax is in [the metadata section](#var). Values live in a JSON file beside the plugin:

| shape | variables file |
|---|---|
| single file `weather.1m.sh` | `weather.1m.sh.vars.json` |
| package `weather.1h.swiftbar/` | `weather.1h.swiftbar.vars.json` (sibling of the directory) |

The path is built by `src/metadata.rs`; the file is created from the declared defaults when the plugin first needs it (`src/metadata.rs`) and is a JSON object of string, number or boolean values (`src/metadata.rs`). It is capped at 1 MiB, and a file that is not a regular file or not JSON is reported instead of being overwritten (`src/metadata.rs`).

Effective values are layered: `<swiftbar.environment>` first, then each declared default, then the variables file (`src/plugin.rs`). Each value is exported under its own name — no prefix — and only when the built-in set, the environment table and a refresh URL have not already defined that name (`src/runner.rs`). A name that is empty or contains `=` or a NUL byte is logged and skipped.

A `refreshplugin` URL may carry variables as extra query keys; an external caller's variables are shown in a prompt before the run, because `PATH` or `LD_PRELOAD` would change what executes (`src/app.rs`, `src/confirm.rs`).

The settings window's Variables tab reads and writes the same file, validating each value against its declared kind (`src/app.rs`, `src/metadata.rs`).

## Actions

A row's click runs its actions in one fixed order, whatever order the parameters appeared in (`src/menu/action.rs`):

1. `webview=true` with a usable `href` — an embedded window.
2. Otherwise a non-empty `href` — a `trayscripter://` URL runs inside the tray, any other URL goes to the operating system.
3. `bash=` or `shell=` — a command, with `param1…paramN` appended in numeric order.
4. `stdin=` — a line written to a streamable plugin's child.
5. `refresh=true` — a re-run after the others settle; a half-second pause follows an external action (`src/menu/action.rs`).

Details that decide behaviour:

- **`bash` versus `shell`.** Both name one shell command; `bash` wins when both are present (`src/menu/action.rs`). Neither is a script file; use one command line, or have the command call a script.
- **Terminal.** `terminal=true` is the default, so a plain `bash=echo hi` opens a terminal window. `terminal=false` runs the command without one (`src/menu/action.rs`).
- **Environment.** A `bash=` action inherits the plugin's environment and variable values, then runs through the configured environment layer: the plugin's working directory, its environment, then the command (`src/menu/action.rs`, `ARCHITECTURE.md`, *Actions*). Whether an action uses the plugin's environment or its own is `action_uses_environment` on the environment entry; the recipes are in [the environments guide](environments.md).
- **Arguments.** `param1…paramN` are appended as separate arguments, sorted numerically, `param0` excluded (`src/model.rs`).
- **Header lines.** A header line's parameters are clickable too: the tray item runs them when it has an action (`src/menu/mod.rs`, `src/app.rs`).
- **Refresh after an action.** `refresh=true` re-runs the plugin only after the other actions settle, so the new output reflects what the action did (`src/menu/action.rs`).

```
Run a command | bash=echo param1=hello param2=world terminal=false
In a terminal | bash=echo param1=terminal terminal=true
Refresh this plugin | refresh=true
```

The fixture `testdata/manual/actions.1m.sh` has one row per action kind.

## Environment variables a plugin can read

The built-in set is written by `src/runner.rs`. Values marked *at launch* are fixed when the tray starts; the rest are rebuilt for every run.

| variable | value |
|---|---|
| `SWIFTBAR` | `1` |
| `SWIFTBAR_PLUGINS_PATH` | the plugin root being walked |
| `SWIFTBAR_PLUGIN_PATH` | the entry file that runs |
| `SWIFTBAR_PLUGIN_CACHE_PATH` | a per-plugin cache directory |
| `SWIFTBAR_PLUGIN_DATA_PATH` | a per-plugin data directory |
| `SWIFTBAR_PLUGIN_REFRESH_REASON` | `FirstLaunch`, `Schedule`, `MenuOpen` or `Manual` |
| `SWIFTBAR_LAUNCH_TIME` | the tray's start time, RFC 3339, at launch |
| `OS_APPEARANCE` | `Dark` or `Light` |
| `OS_VERSION_MAJOR`, `OS_VERSION_MINOR`, `OS_VERSION_PATCH` | the platform version numbers |
| `OS_LAST_SLEEP_TIME`, `OS_LAST_WAKE_TIME` | empty strings |
| `XBARDarkMode` | `true` or `false` |
| `BitBar` | `1` |
| `BitBarDarkMode` | `true` or `false` |
| `XBAR` | `1` |
| `XBAR_PLUGINS_DIR` | the plugin root being walked |
| `TRAYSCRIPTER` | `1` |
| `TRAYSCRIPTER_VERSION` | this program's version |

A package adds the six `PACKAGE_*`/`SWIFTBAR_PLUGIN_PACKAGE_PATH` variables in [packaged plugins](#packaged-plugins).

`SWIFTBAR_VERSION` and `SWIFTBAR_BUILD` are deliberately absent: this program is not SwiftBar, so it exposes no SwiftBar version number. A plugin that needs another variable gets it from `<swiftbar.environment>` or from the variables file, and a person can add one for every plugin in an environment with the environment variables table in the settings window (`src/config.rs`, `Environment::vars`; see [the user guide](user-guide.md)).

## Keyboard

Two different features share this section because plugins and people confuse them.

- **`key=`** is a menu accelerator. It is drawn on the row by the rich renderer and handed to the native menu as an accelerator elsewhere (`src/menu/mod.rs`). It only works while the menu is open.
- **`shortcut=`** is a global hotkey. The platform registers it, and pressing it performs the row's action without opening the menu (`src/hotkey.rs`).

Both take the same chord spelling: modifiers joined by `+`, then one key name, for example `ctrl+alt+t`, `cmd+shift+k`, `f5`, `ctrl+space`. Modifier aliases are `cmd`/`command`/`super`/`meta`, `ctrl`/`control`, `alt`/`option` and `shift`; order and case do not matter, so `ALT+CTRL+T` and `ctrl+alt+t` are one chord (`src/hotkey.rs`, `src/menu/mod.rs`). `key=` accepts the four modifiers it lists; `shortcut=` is parsed by the platform hotkey grammar, which also accepts the longer key names.

Platform behaviour, with the failures stated where they occur:

- On Linux a native menu is built by the host, which may not display or honour an accelerator; the rich renderer matches the chord in its own page, and [the feature matrix](feature-matrix.md) records the column (`src/menu/mod.rs`).
- On Wayland a global hotkey cannot be grabbed, so `shortcut=` is requested from the desktop portal and the person using the desktop binds it (`src/hotkey.rs`). A compositor that refuses the request leaves the chord doing nothing, which is logged.
- A duplicate `shortcut=` replaces the earlier binding and logs the replacement (`src/menu/mod.rs`). A duplicate `key=` is not an error.

## URL commands

A command from a link asks before it runs: the prompt names what it wants to do,
and its answer can be remembered for that plugin and kind (see
[URL permissions](user-guide.md#url-permissions) in the user guide). A menu
row's own `href` runs without asking, and `addplugin` always asks.

A `trayscripter://` URL is a verb in the authority position and a query string: `trayscripter://verb?key=value&key=value` (`src/url.rs`). A trailing slash after the verb is accepted because shells and desktops add one (`src/url.rs`). Query keys are lower-cased and percent-decoded; when a key repeats, the last value wins (`src/url.rs`). An unknown verb is an error (`src/url.rs`).

| verb | parameters | effect |
|---|---|---|
| `refreshallplugins` | none | re-runs every enabled plugin |
| `refreshplugin` | `name=` or `index=`, plus variables | re-runs one plugin |
| `enableplugin` | `name=` | enables and rescans |
| `disableplugin` | `name=` | disables and rescans |
| `toggleplugin` | `name=` | flips the enabled state |
| `addplugin` | `src=`, `src1…srcN=`, or `name=`+`content=`; optional `name=` | installs a script, a set of files or a `.zip` |
| `setephemeralplugin` | `name=`, `content=` or `src=`, optional `exitafter=` | writes a session-only plugin |
| `notify` | `title=`, `subtitle=`, `body=`, `href=`, `silent=` | shows a desktop notification |

### `refreshallplugins`

```
trayscripter://refreshallplugins
```

Re-runs every enabled plugin and updates every tray item. No parameters are read (`src/url.rs`).

### `refreshplugin`

```
trayscripter://refreshplugin?name=style
trayscripter://refreshplugin?index=2&FOO=bar
```

`name` resolves case-insensitively to the first enabled plugin with that name; `index` selects the *n*-th enabled plugin in discovery order, counting from zero (`src/app.rs`, `plugin_index_by_name`). At least one of the two is required (`refreshplugin needs ?name= or ?index=`). Every other query key becomes an environment variable for that run: the name is upper-cased and any character that is not a letter, digit or `_` becomes `_` (`src/url.rs`). When the caller is external, those variables are shown in a prompt first (`src/app.rs`).

### `enableplugin`

```
trayscripter://enableplugin?name=style
```

Enables the named plugin by renaming its `.disabled` suffix away and rescans (`src/url.rs`). `name=` is required.

### `disableplugin`

```
trayscripter://disableplugin?name=style
```

Disables the named plugin by adding the `.disabled` suffix and rescans (`src/url.rs`). `name=` is required.

### `toggleplugin`

```
trayscripter://toggleplugin?name=style
```

Flips the named plugin's enabled state (`src/url.rs`). `name=` is required.

### `addplugin`

```
trayscripter://addplugin?src=https://example.com/hello.5m.sh
trayscripter://addplugin?src=https://example.com/weather.1h.zip
trayscripter://addplugin?name=weather.5m&src1=https://example.com/plugin.sh&src2=https://example.com/graph.png
trayscripter://addplugin?name=inline.5m.sh&content=%23!%2Fbin%2Fsh%0Aecho%20hi
```

Four input forms (`src/url.rs`):

| form | result |
|---|---|
| one `src=` http(s) URL | one script file, named from the URL's last segment |
| one `src=` ending `.zip` | an archive expanded into a package directory (`src/package.rs`) |
| `src1=` … `srcN=` | the files of one package directory, in numeric order |
| `name=` + `content=` | one inline script, at most 1 MiB |

The rules, each enforced with a sentence the log shows:

- `src` and `content` together: `addplugin takes ?src= or ?name=&content=, not both`.
- `src` and `src1…srcN` together: `addplugin takes ?src= or ?src1…?srcN=, not all`.
- More than 32 numbered sources: `addplugin takes at most 32 sources`.
- A source that is not `http://` or `https://`: `addplugin needs ?src=http(s)://…`.
- Two numbered sources with the same last segment: `two sources name the same file`.
- `content` without a `name`: `addplugin with content needs ?name=`; a name that is not 1–64 characters of letters, digits, `.`, `_` and `-`, without a leading dot: `invalid plugin name …` (`src/url.rs`).

The installed name is the last path segment of the URL by default; a package's own root name takes precedence (`weather.1h.swiftbar` becomes `weather.1h`), and `name=` overrides both (`src/app.rs`). A package directory name must be at most 100 bytes, not start with a dot, contain no separator, `..` or NUL, and use only letters, digits, `.`, `_`, `(`, `)`, `+`, `-` and space (`src/package.rs`).

An external caller gets a prompt listing every file, its byte count and its kind, with picture previews and a red warning when anything is not text or an image; nothing is written before the prompt is answered (`src/app.rs`, `src/confirm.rs`, [the user guide](user-guide.md)). A row inside a menu runs the command directly, because a menu names code that is already installed.

### `setephemeralplugin`

```
trayscripter://setephemeralplugin?name=life&content=echo%20alive&exitafter=15
```

Writes a session-only plugin into a private directory that only this run discovers. It disappears after `exitafter` seconds, on quit, and on the next start (`src/url.rs`). `name=` is required and uses the same 1–64 character rule as `addplugin`; `content` and `src` are alternatives (`setephemeralplugin takes ?content= or ?src=, not both`); an `src` must be http(s); an empty `content` removes a plugin of that name. It is one file by construction, so a `.zip` source is refused with `an ephemeral plugin is one file` (`src/url.rs`, `src/app.rs`).

### `notify`

```
trayscripter://notify?title=Hello&subtitle=From%20a%20URL&body=Build%20finished&silent=true
```

Shows a desktop notification (`src/url.rs`). `title` defaults to `trayscripter` and is cut at 128 characters, `subtitle` at 256, `body` at 1024; an empty title means the default (`src/url.rs`). `href` is followed when the notification's default action is used, and must be an absolute URL with a scheme; `silent=true` asks for no sound (`src/url.rs`, `src/notify.rs`).

**The trust model.** A menu row is trusted: it names code that is already on the machine. Any other caller is not: an external `addplugin` or `setephemeralplugin` opens a prompt, and an unanswerable prompt is a refusal (`src/app.rs`). Which sources may run at all is the `url_access` setting: `all`, `cli`, `internal` or `off`, where `all` is the default, `cli` adds `trayscripter --url` to menu rows, `internal` allows only menu rows, and `off` allows nothing including menu rows (`src/url.rs`). The setting, the platform difference for the OS handler, and the refusal messages are in [the user guide](user-guide.md).

## What is not implemented

Three groups, each with the reason and the source that decides it.

**Accepted but with no effect.**

- The row parameter `alwaysvisible` is parsed into the style and read by no renderer (`src/menu/mod.rs`).
- The metadata tag `<xbar.alwaysvisible>` is parsed and reported by the dump and Info pane, and read by no renderer (`src/metadata.rs`, `src/cli.rs`, `src/settings.rs`).
- `<xbar.collapseOnClose>` is parsed and reported; submenu state is not persisted across menus (`src/metadata.rs`, `src/app.rs`).
- `<swiftbar.useTrailingStreamSeparator>` is parsed and reported; the framer always splits on `~~~` (`src/stream.rs`).
- `<swiftbar.hideRunInTerminal>` and `<swiftbar.hideSwiftBar>` are parsed and reported; no row of this program's making corresponds to either (`src/cli.rs`).
- `droptypes`, both the metadata tag and the row parameter, is parsed and logged as having no effect, because the tray exposes no drop target (`src/menu/mod.rs`).
- The row parameter `scale` is read by no code at all; it is one of the keys a corpus plugin invented inside submenu lines (`docs/plugin-compatibility.md`, §5.1).

**SwiftBar-only, and staying unimplemented.**

- The numbered family starts at `param1`. SwiftBar also passes `param0`; this program does not (`src/model.rs`).
- The Shortcuts plugin type is macOS app automation with no Linux or Windows analogue, so `<xbar.type>Shortcuts</xbar.type>` is ignored (`docs/plugin-compatibility.md`, §5.4).
- Binary plugins that carry their metadata in an extended attribute are not supported as such: metadata is read from the file's text, and a compiled plugin still runs as an ordinary file through its shebang (`src/plugin.rs`, `docs/plugin-compatibility.md`, §5.4).

**Implemented, unused by the corpus.**

- `<xbar.type>streamable` and `~~~` frames: one upstream plugin writes frames out of 794 (`src/stream.rs`, `docs/plugin-compatibility.md`, Summary).
- `<xbar.schedule>`: no upstream plugin uses it, though 46 hand-roll a schedule in the script (`src/cron.rs`, `docs/plugin-compatibility.md`, Summary).
- `<swiftbar.refreshdelay>`, `<swiftbar.refreshOnOpen>`, `<swiftbar.persistentWebView>`, `<trayscripter.refreshRunningStreamable>`: implemented and exercised by `testdata/manual/cron.2m.sh` and the run tests, unused by the corpus (`src/app.rs`, `src/scheduler.rs`).

A feature that is honoured but only by the rich renderer is not listed here; that is a renderer limit, and [the feature matrix](feature-matrix.md) is where it is recorded per platform.
