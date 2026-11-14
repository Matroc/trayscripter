#!/bin/sh
# One row per action kind. `terminal=true` needs the configured terminal, and
# the webview row loads a page that needs no network.
cat <<'EOF'
:play.circle:
---
Open the browser | href=https://example.com
Run a command | bash=echo param1=hello param2=world terminal=false
In a terminal | bash=echo param1=terminal terminal=true
Embedded page | webview=true webvieww=420 webviewh=260 href="data:text/html,<h1>Hello</h1><p>An embedded window</p>"
Refresh this plugin | refresh=true
EOF
