#!/bin/sh
# <xbar.var>string(GREETING="Hello"): Who to greet.</xbar.var>
# <xbar.var>number(COUNT="2"): How many times.</xbar.var>
# <xbar.var>boolean(LOUD="false"): Shout it.</xbar.var>
# <xbar.var>select(STYLE="plain"): How to write it. [plain, upper, reversed]</xbar.var>
value="${GREETING:-Hello}"
case "${STYLE:-plain}" in
  upper) value=$(printf '%s' "$value" | tr '[:lower:]' '[:upper:]') ;;
  reversed) value=$(printf '%s' "$value" | rev) ;;
esac
[ "${LOUD:-false}" = "true" ] && value="$value!"
i=0
lines=""
while [ "$i" -lt "${COUNT:-2}" ]; do
  lines="$lines$value ($i)\n"
  i=$((i + 1))
done
printf ':user.circle:\n---\n%b\n' "$lines"
