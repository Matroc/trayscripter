#!/bin/sh
# <xbar.droptypes>public.png, public.file-url</xbar.droptypes>
# fold expands in place; sfconfig is base64 JSON that paints the symbol with a
# gradient and scales it; sfvalue fills only part of it.
cat <<'EOF'
:list:
---
Folded group | fold=true
-- Folded child | bash=echo param1=folded-one terminal=false
-- Another child | bash=echo param1=folded-two terminal=false
:gear: Gradient and large | sfconfig=eyJjb2xvcnMiOiBbIiNmZjAwMDAiLCAiIzAwZmYwMCJdLCAic2NhbGUiOiAibGFyZ2UifQ==
:gear: Partial fill | sfvalue=0.4
Always visible | alwaysvisible=true bash=true terminal=false
EOF
