#!/bin/bash
# Wireless screens (py/cast.py), sender and receiver: tests/cast/run.sh. The
# part with Wi-Fi needs Linux with mac80211_hwsim and snd-aloop, and root.
set -euo pipefail
cd "$(dirname "$0")"
docker build -q -t kb-cast-test . > /dev/null
rc=0
echo "Over the network:"
docker run --rm -v "$PWD/../..:/src:ro" kb-cast-test timeout 100 bash /src/tests/cast/lan.sh || rc=1
if [ "$(uname)" = Linux ] && modinfo mac80211_hwsim > /dev/null 2>&1; then
    echo "Over Wi-Fi Direct:"
    trap 'docker rm -f kb-desk kb-tv > /dev/null 2>&1' EXIT
    sudo bash ./wifi.sh || rc=1
else
    echo "(no pretended Wi-Fi here: that part was left out)"
fi
exit $rc
