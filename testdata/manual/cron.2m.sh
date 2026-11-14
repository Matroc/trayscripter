#!/bin/sh
# <swiftbar.schedule>*/2 * * * *</swiftbar.schedule>
printf ':clock: Cron schedule\n---\nLast fired | bash=true terminal=false\n%s\n' "$(date '+%Y-%m-%d %H:%M:%S')"
