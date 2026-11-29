# Feature matrix: what works where

For anyone asking whether a plugin feature works on their platform. One row per
feature, one column per renderer, one `partial` footnote per limitation. The
plugin-side syntax and semantics belong to [the plugin reference](plugin-reference.md);
this document only says which renderer honours each key and why a cell is not a
plain `yes`.

## How the renderer is chosen

Every plugin menu is drawn by one of two renderers: the **rich** one (a webview
page, `src/menu/html.rs`) or the platform's **native** menu (`muda` on macOS and
Windows, the StatusNotifier D-Bus menu on Linux, `src/menu/mod.rs`
`to_native`). How a line of output becomes a node of that model, and how each
node becomes a native widget, belongs to [the architecture](../ARCHITECTURE.md)
(sections 11 and 12).

`menu_renderer` accepts three values (`src/config.rs` `valid_menu_renderer`):
`auto`, `native` and `rich`. `renderer_choice` (`src/menu/mod.rs`) decides in
this order (after a model that cannot be built at all, which answers
`the menu cannot be built`):

1. Both renderers already failed for this plugin → native, reason
   `neither renderer worked here before`.
2. The rich renderer already failed for this plugin → native.
3. The native renderer already failed for this plugin → rich.
4. `menu_renderer = native` → native.
5. The session has no rich renderer (`webview::rich_unavailable_reason`) →
   native, with that reason.
6. `menu_renderer = rich` → rich.
7. `MenuModel::needs_rich` → rich.
8. Otherwise native.

Failures are latched per plugin in `App::rich_menu_failures` and
`App::native_menu_failures` (`src/app.rs`), so a renderer that fails once is not
retried for that plugin until the configuration reloads; the decision and its
reason are logged as `menu renderer: <renderer> (<reason>)` and shown in the
plugin's Info tab.

`needs_rich` (`src/menu/mod.rs` `nodes_need_rich`) is true when any node
carries:

| forces the rich renderer | does **not** force it |
|---|---|
| a usable `color`, `sfcolor` or any `sfcolorN` (a value that parses as a colour) | `image=`, `templateimage=` |
| `font` that parses as a CSS font family | `checked`, `disabled` |
| `size`, `badge`, `tooltip` | `key=`, `shortcut=` |
| `alternate`, `fold` | |
| a non-empty `sfconfig` palette or any `sfvalue` | |
| `md`, `ansi` | |
| an SVG row picture (`EntryImage::Svg`) | |

A row whose picture is SVG forces the rich renderer because only the page
embeds SVG; the native menu and the tray item draw no picture for it
(`src/menu/mod.rs` `is_svg`, `to_native_node`).

## Menu features

`rich` is the webview page; the three native columns are the platform menu
(`muda` on macOS and Windows, StatusNotifier on Linux); `tray item` is the menu
bar or panel icon the first line of output becomes. The tray item draws a
`templateimage=`/`image=`/`sfimage=` picture and the `:symbol:` glyph
(`src/tray/render.rs` `render_line`, `src/present/item/trayicon.rs` `icon_for`); an SVG
picture is skipped there, because that slot is a small bitmap.

| feature | rich | macOS native | Windows native | Linux native | tray item |
|---|---|---|---|---|---|
| plain text | yes | yes | yes | yes | yes |
| `color` | yes | no | no | no | no |
| `sfcolor` on the leading symbol | yes | partial¹ | partial² | no | no |
| `sfcolorN` inline symbols | yes | no | no | no | no |
| `font`, `size` | yes | no | no | no | no |
| `badge` | yes | no | no | no | no |
| row `tooltip` | yes | no | no | no | header line only |
| `checked` | yes | yes | yes | yes | no |
| `disabled` | yes | yes | yes | yes | no |
| `alternate` (forces rich) | yes | no | no | no | no |
| `fold` (forces rich) | yes | no | no | no | no |
| `alwaysvisible` | no | no | no | no | no |
| `symbolize=false` (keeps `:name:` literal) | yes | yes | yes | yes (no icon column)¹⁴ | yes |
| `dropdown=false` (row hidden from the menu) | yes | yes | yes | yes | yes |
| `trim` | yes | yes | yes | yes | yes |
| `sfconfig` palette, `sfvalue` | yes | partial³ | partial⁴ | no | no |
| `key=` accelerator | yes (in-page) | yes | yes | partial⁵ | no |
| `shortcut=` global hotkey | yes | yes | yes | partial⁶ | no |
| `image=` raster | yes | yes | yes | no | yes |
| `templateimage=` | yes | partial⁷ | partial⁸ | no | partial⁹ |
| `sfimage=` | yes | yes | yes | no | yes |
| `sfsize` | yes | yes | yes | no | no |
| `width=`, `height=` | yes | yes | yes | no | no |
| SVG image | yes | no | no | no | no |
| `:symbol:` tokens | yes | yes | yes | no | yes |
| `ansi=` | yes | no | no | no | no |
| `md` | yes | no | no | no | no |
| `emojize` (default on) | yes | yes | yes | yes | yes |
| `length=` | yes | yes | yes | yes | yes |
| `---` separators | yes | yes | yes | yes | n/a |
| submenus | yes | yes | yes | yes | n/a |
| `webview=`, `webvieww=`, `webviewh=`, `zoom=`, `terminal=`, `refresh=`, `bash=`/`shell=`/`stdin=`, `param1..N`, `href` | yes | yes | yes | yes | n/a |
| drop targets (`droptypes`) | no | no | no | no | no |
| `~~~` streaming | yes | yes | yes | yes | yes |
| a failed run (non-zero exit or timeout) | reported in the `Plugins` submenu and the window | no item | no item | no item | no item; the app tray appears when nothing else shows |
| open state across refreshes | partial¹⁰ | partial¹¹ | partial¹² | partial¹³ | yes |

¹ macOS builds the symbol as a template icon painted in the menu's own text
colour, so `sfcolor` parses but does not reach the glyph.

² Windows uses the same theme-coloured bitmap as macOS; `sfcolor` is not applied
to it.

³ `sfconfig` is decoded and validated, but the native menu only has a
theme-tinted template icon, so no gradient is drawn.

⁴ Same as macOS: the palette reaches no native widget, only the theme colour
does.

⁵ The accelerator is published in the D-Bus menu item
(`shortcut_keys` in `src/menu/mod.rs`); whether the host draws or activates it
is the host's decision, and several hosts ignore it.

⁶ A Wayland session receives global hotkeys as a portal request
(`src/hotkey.rs` `Backend::Portal`), which the person can rebind or refuse; an
X11 session grabs the chord directly.

⁷ A native menu has no template-icon concept, so the image is pre-tinted with
the theme colour before it is handed to `muda`.

⁸ Same pre-tinting on Windows; the image is not re-coloured by the platform.

⁹ The macOS tray item keeps the template bit (`set_icon_templated`), the other
platforms draw the pre-tinted bitmap.

¹⁰ Open state is page-side: the in-process popup reopens each panel by id in
`trayscripterSetRows` (`src/menu/html.rs`), while the Wayland menu process
replaces the page's rows (`src/webview.rs`) and the replaced panels start
closed.

¹¹ A native menu is rebuilt on every refresh, so an open submenu closes with the
old menu; the platform keeps no state to restore.

¹² Same rebuild on Windows.

¹³ Same rebuild on Linux.

¹⁴ Linux native menus draw no icons, so a resolved symbol is dropped from
the text; set `symbolize=false` to keep the `:name:` token.

In the `tray item` column `yes` for `open state across refreshes` means the item
persists while the menu is closed and redrawn: a tray item has no submenu state
to lose.

`width`/`height` size the picture a native menu receives, which is
`image=`/`templateimage=`; a symbol row is rasterised at its own size instead
(`sfsize`, or the menu's icon size), so the box does not resize it.

`alwaysvisible` and drop targets are accepted and have no effect at all: the row
parameter `alwaysvisible` is read into no field of `present::RowView`, so no
renderer can act on it (`src/present/resolve.rs`), the `<xbar.alwaysvisible>` tag is read
only by the CLI dump and the settings page (`src/metadata.rs`, `src/cli.rs`,
`src/settings.rs`), and `droptypes` is reported as having no effect because this
tray exposes no drop target (`src/menu/mod.rs`).

## Platform notes

### Linux

Menu rows carry no icons at all: `MenuItemSpec` (`src/tray/mod.rs`) has no icon
field and `to_item` (`src/tray/sni.rs`) publishes empty `icon_name` and
`icon_data`, which is why every picture row is `no` in the Linux native column.
`key=` is advisory: the accelerator travels in the menu item and the host
decides whether to show it. A tray item is always compact (`compact_items`):
one glyph, no label.

### macOS

Only macOS puts a title beside a tray icon: `Tray::set_title` is
`#[cfg(target_os = "macos")]` (`src/tray/mod.rs`) and `title_for` feeds it. A
transparent menu surface carries no shadow by default, because WebKit renders a
hairline where a blur meets a faint shadow (`src/config.rs` `menu_shadow`; the
shadow is drawn on the `.shade` element in `src/menu/html.rs`).

### Windows

The tray tooltip is cut to 127 UTF-16 units plus an ellipsis, because
`NOTIFYICONDATAW.szTip` holds 128 units and `tray-icon` copies that many without
a word (`tooltip_text` in `src/tray/mod.rs`). A tray item is always compact,
because Windows gives it one small bitmap and no label (`compact_items`).

### Wayland

A rich menu on Linux runs as a second process (`src/control.rs`
`spawn_menu_process`, `--menu-window`; module documentation at
`mod menu_process` in `src/webview.rs`), because a Wayland client cannot place
its own window: the surface is the layer shell there, a fullscreen window where
the compositor has no layer shell, and X11 keeps the placement the window
manager gives. A Wayland client also cannot read the screen: a `menu_backdrop =
screenshot` picture is requested from the tray (`ControlRequest::MenuBackdrop`),
which is the process that may ask the desktop portal (`src/portal.rs`), and the
menu stays transparent when no picture arrives.

Global hotkeys on Wayland are a portal request the person can rebind or refuse
(`src/hotkey.rs`).

### X11

An X11 window under a compositor shows only what it is told to damage, so the
menu page carries a damage script (`trayscripterDamage`, `damageViewport` in
`src/menu/html.rs`) and the window is redrawn after a row update
(`MenuPopup::redraw`, `src/webview.rs`).

### The `muda` boundary

`&` becomes `&&` only where a `muda` widget reads the text: `muda_text`
(`src/menu/mod.rs`) doubles it for macOS and Windows, while the StatusNotifier
labels and the rich page take the text as the plugin wrote it.

## Plugin shapes

| shape | scanned | scheduled | actions | variables | source preview | removal |
|---|---|---|---|---|---|---|
| single file `<name>.<interval>.sh`, or any name whose first line is a `#!` line (AppleScript included) | yes | yes | yes | yes | yes | yes |
| single file with no extension, executable | yes | if the name carries an interval | yes | yes | yes | yes |
| a `.py`/`.rb`/`.js` file without a `#!` line, a picture, a document, a helper script, any other directory | no — an asset | — | — | — | — | — |
| packaged directory with `plugin.*` | yes | yes | yes | yes | yes | yes |
| ephemeral (`setephemeralplugin`) | yes, for the run that made it | yes | yes | yes | yes | yes |
| installed from a URL (`addplugin`) | the shape it installs | as that shape | as that shape | as that shape | as that shape | as that shape |

A plugin directory is read one level deep; a plain subdirectory is an asset
store and is never entered (`src/plugin.rs`, `scan_root`), so a file there cannot
become a tray item. `docs/plugin-reference.md` lists which names count as
plugins.

A packaged directory is one plugin: `plugin::is_bundle_dir` (`src/plugin.rs`)
finds its `plugin.*` entry, the directory name carries the interval (`weather.1h`,
`weather.1h.swiftbar`, both equal), and the directory is the working directory
the script runs in (`Plugin::working_dir`). Its picture rows obey the same
renderer columns as any other plugin: an SVG row forces the rich renderer, and
the native menu shows no picture for it.

An ephemeral plugin lives in `<name>.sh` inside the ephemeral directory, which
joins discovery for the run that created it only (`src/ephemeral.rs`); its
lifetime is bounded by `exitafter` and by the run, not by a file on disk the
user owns.

The installation a URL performs produces one of the two file shapes above and
changes nothing else about how the plugin is scanned, run or removed; see
[the plugin reference](plugin-reference.md) for the URL verbs and
[the user guide](user-guide.md) for the preview dialog.
