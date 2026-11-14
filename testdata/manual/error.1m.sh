#!/bin/sh
# Deliberately broken: an unterminated quote, an invalid length, and a body
# row whose sfconfig does not decode.
cat <<'EOF'
:exclamationmark.triangle: Errors | tooltip="unterminated quote" length=banana
---
Broken row | color="red bash=true terminal=false
Bad sfconfig | sfconfig=!!! bash=true terminal=false
EOF
