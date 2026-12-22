#!/bin/sh
# Purpose:
# Cargo target runner: gives every test process its own temporary directory and removes it.
#
# Called from:
# - `.cargo/config.toml`, for `cargo test`, `cargo bench` and `cargo nextest run`.
#
# Key details:
# - TMPDIR becomes `<system tmp>/et<pid of this script>`, so whatever a test, the compiler or a
#   compiled fixture writes under the temporary directory is removed when the process ends,
#   after a failure or a panic too.
# - A run killed with SIGKILL leaves its directory; the next run removes the directories whose
#   process is gone. The directory of a live process is never touched.
# - `.pid` in a directory holds the test binary's own pid, so a binary that outlives a
#   SIGKILLed runner keeps its directory.
# - ELEPHC_KEEP_TEST_DIRS=1 keeps everything, for debugging a fixture.
# - Binaries that are not test or bench executables (`cargo run`) run unchanged.

case "$1" in
    */deps/*) ;;
    *) exec "$@" ;;
esac
[ -z "$ELEPHC_KEEP_TEST_DIRS" ] || exec "$@"
[ -z "$ELEPHC_TEST_SHARED_TMP" ] || exec "$@"

base="${TMPDIR:-/tmp}"
base="${base%/}"

# Removes one test directory, including fixtures a test made unreadable on purpose.
discard() {
    rm -rf "$1" 2>/dev/null && return 0
    chmod -R u+rwX "$1" 2>/dev/null
    rm -rf "$1" 2>/dev/null
}

for stale in "$base"/et[0-9]*; do
    [ -d "$stale" ] && [ -O "$stale" ] || continue
    owner="${stale##*/et}"
    case "$owner" in
        *[!0-9]*) continue ;;
    esac
    kill -0 "$owner" 2>/dev/null && continue
    child=""
    [ -r "$stale/.pid" ] && read -r child < "$stale/.pid"
    [ -n "$child" ] && kill -0 "$child" 2>/dev/null && continue
    discard "$stale"
done

root="$base/et$$"
mkdir -p "$root" || exec "$@"
export ELEPHC_TEST_SHARED_TMP="$base"
export TMPDIR="$root"

trap 'discard "$root"' EXIT
trap 'exit 129' HUP
trap 'exit 130' INT
trap 'exit 143' TERM

# The inner shell records its pid and becomes the test binary.
sh -c 'echo $$ > "$TMPDIR/.pid"; exec "$@"' sh "$@"
status=$?
# Report a signal death as one, so the harness still names the signal.
if [ "$status" -gt 128 ]; then
    discard "$root"
    trap - EXIT HUP INT TERM
    kill -"$((status - 128))" $$
fi
exit "$status"
