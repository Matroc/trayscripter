#!/bin/sh
# Rows that carry the app's own scheme in href. They run inside the tray, so
# none of them needs `--register-scheme`. The last row is the expected-error
# case: `file:` is not an http(s) source, so the reason lands in the log.
cat <<'EOF'
:arrow.triangle.2.circlepath:
---
Ephemeral item | href=trayscripter://setephemeralplugin?name=row&content=printf%20'Made%20by%20a%20row%5Cn---%5CnFrom%20a%20row%5Cn'&exitafter=20
Notify me | href=trayscripter://notify?title=From%20a%20row&body=The%20scheme%20ran
Refresh everything | href=trayscripter://refreshallplugins
Install a plugin | href=trayscripter://addplugin?name=row.5m.sh&content=%23!%2Fbin%2Fsh%0Aecho%20Row%20plugin
CLI helper | bash=trayscripter param1=--url param2=trayscripter://toggleplugin?name=styled terminal=false
Rejected source | href=trayscripter://addplugin?src=file:///tmp/x
EOF
