#!/bin/sh
# <xbar.var>string(NAME="World"): Who to greet.</xbar.var>
printf 'Hello %s\n---\nSet | bash=/bin/true\n' "${NAME:-World}"
