#!/bin/bash
# Megabyte's desktop, compiled for Kilobyte Update (which has no compiler):
#
#   tools/build-megabyte.sh           (Debian 13 with rustc and cargo; root is
#                                     not needed) test it and compile it for
#                                     this computer into
#                                     megabyte/bin/megabyte-ARCH
#   tools/build-megabyte.sh source-id a checksum of the source; it is kept in
#                                     megabyte/bin/source-id, so the updater
#                                     knows that program and source belong
#                                     together
#
# GitHub runs this after every change to the source on the megabyte branch
# (.github/workflows/megabyte.yml) and commits the result there.
set -euo pipefail
cd "$(dirname "$0")/../megabyte"

if [ "${1:-}" = source-id ]; then
    find Cargo.toml src font lang -type f | LC_ALL=C sort | xargs sha256sum | sha256sum | cut -d ' ' -f 1
    exit 0
fi
export CARGO_TARGET_DIR=${CARGO_TARGET_DIR:-/tmp/megabyte-target}
cargo test --offline
cargo build --release --offline
mkdir -p bin
install -m 755 "$CARGO_TARGET_DIR/release/megabyte" "bin/megabyte-$(dpkg --print-architecture)"
ls -l bin
