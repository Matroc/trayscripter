#!/bin/sh
# The first line is the menu-bar item: a symbol alone keeps it narrow.
printf ':sparkle: | tooltip="The styled demo plugin"\n'
printf -- '---\n'
printf 'ANSI \033[31mred\033[0m | ansi=true bash=true terminal=false\n'
cat <<'EOF'
Coloured | color=#ff8800 bash=true terminal=false
:bell.fill: Symbol colour | sfcolor=#00aaff bash=true terminal=false
Typed | font="SF Mono, Menlo" size=14 bash=true terminal=false
Badge | badge=NEW bash=true terminal=false
Markdown **bold** *italic* `code` | md=true bash=true terminal=false
Hover me | tooltip="A tooltip forces the rich menu" bash=true terminal=false
Shortcut | key=ctrl+k bash=echo param1=shortcut terminal=false
A row title long enough to be cut | bash=true length=22 terminal=false
Base row | bash=true terminal=false
Alternate row | alternate=true bash=true terminal=false
Always visible | alwaysvisible=true bash=true terminal=false
EOF
