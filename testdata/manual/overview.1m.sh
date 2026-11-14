#!/bin/sh
# The first two lines are the tray item's cycling states: the same text and the
# same width, so the item does not jump when it alternates between them (every
# five seconds). `dropdown=false` keeps the second state out of the menu.
cat <<'EOF'
:gear: Overview
:gear.fill: Overview | dropdown=false
---
Header row | bash=echo param1=header terminal=false
Checked row | bash=true checked=true terminal=false
Disabled row | bash=true disabled=true terminal=false
---
Submenu
-- Child | bash=echo param1=child terminal=false
---- Grandchild | bash=echo param1=grandchild terminal=false
EOF
