# Problems

## M4 open items

### macOS cross-target check needs an SDK this VM does not have

`cargo check --target aarch64-apple-darwin` now stops in
`objc2-exception-helper`'s build script: the host `cc` (aarch64 Linux) rejects
`-arch` and `-mmacosx-version-min`, so no macOS C toolchain is available. The
non-Linux `cfg` arms are shared with Windows and compile there
(`x86_64-pc-windows-msvc`), so the macOS-specific differences remain
unverified by the compiler. Not fixed: this is a missing SDK, not a code
defect.

### The menu backdrop is a still image outside macOS and Windows

GTK here never hands alpha to the window buffer, so a Linux menu window is
opaque and the page paints a grab of the screen behind its panels. The grab is
in-process (GDK), so no screenshot tool is needed; the cost is a backdrop that
does not move while the menu is open. Not verified: the `transparent` mode on
Linux, which needs a compositing desktop. On macOS the same mode needs the
Screen Recording permission, which is why `auto` there picks the transparent
window instead.

### The harness can run out of process slots

This VM's cgroup allows 2048 pids and is shared with roughly 1900 kernel
threads, so only a few dozen slots are free. WebKitGTK menus allocate a web
process and several threads each, and a capture spawns another process; past
the ceiling, thread creation fails with `EAGAIN` and GLib aborts the process
(`GLib-ERROR: creating thread 'pool-spawner'`). That is the environment, not the
code: the same binary rendered panels, submenus and a reopen successfully while
slots were free. Re-run harness checks when `cat /sys/fs/cgroup/pids.current`
shows headroom.

### The focus-loss rule runs ahead of the implementation

`ARCHITECTURE.md` §4 describes a dismissal rule that also spares a focus loss
while the pointer is inside one of the menu's own windows. The implementation
cannot see the pointer: `tao` exposes no cursor query, and the page only reports
clicks. What it does instead is ignore a focus loss for 400 ms after placing a
window and to any window of ours. A real pointer test needs `XQueryPointer`,
`NSEvent.mouseLocation` and `GetCursorPos`, one per platform. Open until the
architecture text is corrected to the implemented rule or the queries are
written.

### Action ids are namespaced by 32 bits

`Plugin::fnv8` keeps the low 32 bits of FNV-1a-64, and `on_webview_ipc` trusts
that prefix to decide which plugin may dispatch an action id. Two plugin files
*can* therefore share a prefix, and a row in one menu then runs the other
plugin's snapshotted parameters. The capability gained is nil — placing the
second file already means running code as the user — but the comment that a page
cannot drive another plugin's menu is a promise the 32-bit namespace cannot keep
in theory. Keying the dispatch map by `(plugin id, menu id)` instead of a
prefix would make it exact. Not changed: the ids are also the wire format of the
page and every stored action, and no gain justifies the churn today.

### macOS: Escape may not reach a borderless menu

A borderless window of an accessory app is not guaranteed to become key, so the
page may never see `Escape`. Dismissal then rests on a click outside the panels
(which the menu consumes), on an item, or on losing focus to another
application — all of which are handled. Not worked around with a global event
tap: that would require accessibility permissions and would fire for every app.
