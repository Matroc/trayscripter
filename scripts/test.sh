#!/bin/sh
# Run the test suites with a visible process budget.
#
# Every test that starts a plugin spawns a shell, and a container whose PID 1
# does not reap leaves those children behind as zombies until `pids.max` is
# reached — at which point the failure is `failed to spawn thread: Resource
# temporarily unavailable`, in tests that have nothing to do with processes.
# This wrapper says how much of the budget is free before and after, and
# defaults to one test thread so a leak is not amplified by parallelism.
#
#   scripts/test.sh                     # default features, one thread
#   scripts/test.sh --threads 4         # default features, four threads
#   scripts/test.sh --no-default-features
set -eu

threads=1
features=""
while [ $# -gt 0 ]; do
    case "$1" in
        --threads) threads=$2; shift 2 ;;
        --no-default-features) features="--no-default-features"; shift ;;
        *) echo "usage: $0 [--threads N] [--no-default-features]" >&2; exit 2 ;;
    esac
done

budget() {
    max=$(cat /sys/fs/cgroup/pids.max 2>/dev/null || echo "?")
    now=$(cat /sys/fs/cgroup/pids.current 2>/dev/null || echo "?")
    zombies=$(ps -eo stat= 2>/dev/null | grep -c '^Z' || true)
    echo "pids $now/$max, zombies $zombies"
    case "$max" in
        ''|*[!0-9]*) return 0 ;;
    esac
    [ "$max" = "max" ] && return 0
    free=$((max - now))
    if [ "$free" -lt 200 ]; then
        echo "warning: only $free pids free; a suite that spawns will fail with EAGAIN" >&2
        echo "         restart the container, or run it with a reaping init (--init)" >&2
    fi
}

before=$(ps -eo stat= 2>/dev/null | grep -c '^Z' || true)
echo "before: $(budget)"
# shellcheck disable=SC2086
if cargo test $features -- --test-threads="$threads"; then
    status=0
else
    status=$?
fi
after=$(ps -eo stat= 2>/dev/null | grep -c '^Z' || true)
echo "after:  $(budget)"
echo "zombies: $before -> $after"
# A few per run are expected: three tests start a background descendant on
# purpose (a plugin that leaves work behind must not hold its run), and a
# container whose init reaps clears them. A large jump is a leak.
if [ "$after" -gt $((before + 20)) ]; then
    echo "warning: this run left $((after - before)) zombies; an init that reaps would clear them" >&2
fi
exit "$status"
