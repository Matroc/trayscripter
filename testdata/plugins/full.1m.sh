#!/bin/sh
cat <<'EOF'
Full | tooltip="full fixture"
---
Item | bash=/bin/true param1=one refresh=true
Submenu
-- Child
---- Grandchild | checked=true
-- ---
-- Other | disabled=true
EOF
