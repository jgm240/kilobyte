#!/bin/bash
# The compiled desktop with programs that are not its own: on an X server
# (clips.sh) and without one (typed.sh). Needs Docker:
#
#   tests/desktop/run.sh [COMPILED-MEGABYTE]
#
# Without it, the one GitHub compiled for this computer's processor.
set -uo pipefail
cd "$(dirname "$0")/../.." || exit 1
case $(uname -m) in x86_64) a=amd64 ;; aarch64 | arm64) a=arm64 ;; *) a=i386 ;; esac
m=$(realpath "${1:-megabyte/bin/megabyte-$a}") rc=0
docker build -q -t kb-desktop-test tests/desktop > /dev/null || exit 1
for t in clips typed; do
    echo "--- $t"
    docker run --rm -v "$PWD:/src:ro" -v "$m:/megabyte:ro" kb-desktop-test timeout 120 bash "/src/tests/desktop/$t.sh" || rc=1
done
exit $rc
