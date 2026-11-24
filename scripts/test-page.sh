#!/bin/sh
# The settings page is a program of its own: this checks that it parses and
# runs the tests of the parts that are pure logic. Node is the only requirement,
# and nothing needs installing — `node --test` is built in.
set -eu

here=$(CDPATH= cd -- "$(dirname -- "$0")/.." && pwd)
cd "$here"

# `.mjs` is a module and `node --check` reads it as one; a `.js` asset is
# checked as a module too, because that is how the page loads it.
for file in assets/settings/*.js; do
    node --input-type=module --check < "$file"
done
for file in assets/settings/page/*.mjs assets/menu/*.mjs; do
    node --check "$file"
done

if [ -d tests/page ]; then
    # A shell glob, not a directory: older Node releases treat a bare path as a
    # module to load.
    node --test tests/page/*.test.mjs
fi
