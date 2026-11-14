#!/bin/sh
# Deliberately fails: the tray shows its error state and the menu names the
# status instead of output, because a failed run has no menu.
echo "failing on purpose" >&2
exit 3
