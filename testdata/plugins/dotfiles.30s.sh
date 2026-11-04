#!/bin/sh
cat <<'EOF'
:arrow.up.circle.fill: | symbolize=true tooltip="dotfiles: 3 package(s), 0 brew cask(s) to apply"
---
apply home: yes (3 package(s)), system: no | size=11
inputs: 2 changed | size=11
package 1.0 → 1.1 | size=11
---
Update now… | bash=/bin/true terminal=false refresh=false
Check now | bash=/bin/true terminal=false refresh=true
EOF
