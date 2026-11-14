# Third-party notices

trayscripter ports parsing, parameter, metadata and menu-tree semantics from:

- **SwiftBar** — https://github.com/swiftbar/SwiftBar — MIT
- **xbar** — https://github.com/matryer/xbar — MIT

The original MIT notice for those projects is reproduced below. Their
copyright remains with their respective authors.

```
MIT License

Copyright (c) the SwiftBar and xbar authors

Permission is hereby granted, free of charge, to any person obtaining a copy
of this software and associated documentation files (the "Software"), to deal
in the Software without restriction, including without limitation the rights
to use, copy, modify, merge, publish, distribute, sublicense, and/or sell
copies of the Software, and to permit persons to whom the Software is
furnished to do so, subject to the following conditions:

The above copyright notice and this permission notice shall be included in all
copies or substantial portions of the Software.

THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR
IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY,
FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL THE
AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER
LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM,
OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN THE
SOFTWARE.
```

## Bundled assets

**Phosphor Icons** — https://phosphoricons.com — MIT. The bundled font and
stylesheet licence is in `assets/phosphor/LICENSE`.

## Rust dependencies

The licence of each crate is declared in its own `Cargo.toml`; `Cargo.lock`
pins versions but carries no licence field, so this file lists the direct
dependencies that are linked into the shipped binary.

| Crate | Licence |
|---|---|
| `ksni`, `tray-icon`, `tao`, `muda`, `getrandom`, `dark-light`, `anyhow`, `log`, `dirs`, `globset`, `base64`, `fontdb`, `fontdue`, `time`, `serde`, `serde_json`, `toml`, `anstyle-parse`, `global-hotkey`, `libc` | MIT or Apache-2.0 (per crate metadata); `ksni` is Unlicense |
| `image` | MIT or Apache-2.0 |
| `zbus`, `tokio`, `rfd` | MIT |
| `emojis` | `(MIT OR Apache-2.0) AND Unicode-3.0`; the Unicode data terms are available from the crate distribution |

| `wry` | MIT or Apache-2.0 (per crate metadata) |
| `ureq` | MIT or Apache-2.0 (per crate metadata) |
| `xcap` | Apache-2.0 |

`cc` (MIT or Apache-2.0) is a build-script dependency: on macOS it compiles
`src/notify_macos.m`, this project's own Objective-C, into the binary. It is a
build-time tool, not a linked library.

Run `cargo metadata` (or a licence bundler such as `cargo-about`) for the
authoritative list with the exact versions in `Cargo.lock`.

## Platform webview runtimes

The `webview` feature links a platform web engine. None of them is vendored or
redistributed with trayscripter's sources.

| Component | Platform | Licence | Linked how |
|---|---|---|---|
| WebKitGTK 4.1 (`webkit2gtk-4.1`, `javascriptcoregtk-4.1`) | Linux | LGPL-2.1 | dynamically linked system library |
| libsoup 3 | Linux | LGPL-2.1 | dynamically linked system library |
| WKWebView | macOS | part of the operating system | system framework |
| WebView2 runtime | Windows | Microsoft, proprietary | runtime component installed on the machine, not redistributed |
