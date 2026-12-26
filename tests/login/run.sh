#!/bin/bash
# The login screen: tests/login/run.sh (needs Docker). In a real computer it is
# tried by tests/login/pc.sh.
cd "$(dirname "$0")/../.." || exit 1
docker run --rm -v "$PWD:/src:ro" "${1:-debian:trixie}" bash -c '
    command -v systemd-analyze > /dev/null || { apt-get update -qq; apt-get install -y -qq --no-install-recommends systemd > /dev/null 2>&1; }
    bash /src/tests/login/t.sh'
