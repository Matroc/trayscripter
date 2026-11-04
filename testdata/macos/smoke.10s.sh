#!/bin/sh
# <xbar.title>trayscripter macOS smoke test</xbar.title>
# <xbar.version>1.0</xbar.version>
# <xbar.desc>Checks the tray title, a Phosphor symbol, menu items, an action and a submenu.</xbar.desc>
cat <<'EOF'
:gear: trayscripter | tooltip="macOS smoke test"
---
Refresh now | refresh=true
Open example | href=https://example.com
Echo action | bash=/bin/echo param1=hello terminal=false
---
Submenu
-- Checked | checked=true bash=/bin/true terminal=false
-- Disabled | disabled=true
EOF
