#!/bin/sh
# <xbar.title>refreshOnOpen test</xbar.title>
# <swiftbar.refreshOnOpen>true</swiftbar.refreshOnOpen>
printf 'refreshed %s\n' "$(date +%H:%M:%S)"
printf -- '---\n'
printf 'This text is produced by a fresh MenuOpen run.\n'
