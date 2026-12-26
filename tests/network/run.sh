#!/bin/bash
# Active Directory (kb-domain), shared folders (kb-share) and remote desktops
# (py/rdp.py) with real servers,
# in Docker containers: tests/network/run.sh. GitHub does it for every change to
# them (.github/workflows/network.yml).
set -euo pipefail
cd "$(dirname "$0")"
kb=$(cd ../../rootfs/usr/lib/kilobyte && pwd)
docker build -q -t kb-network . > /dev/null
ADMINPW="Aa1-$(openssl rand -hex 8)" USERPW="Bb2-$(openssl rand -hex 8)"
export ADMINPW USERPW
rc=0
echo "Shared folders:"
docker run --rm -e USERPW -v "$PWD/share.sh:/t.sh:ro" -v "$kb:/k:ro" kb-network bash /t.sh || rc=1
echo "Remote desktops:"
docker run --rm -e USERPW -v "$PWD/rdp.sh:/t.sh:ro" -v "$kb:/k:ro" kb-network bash /t.sh || rc=1
echo "Active Directory:"
trap 'docker rm -f kb-dc > /dev/null 2>&1; docker network rm kb-corp > /dev/null 2>&1' EXIT
docker network create --subnet 172.29.7.0/24 kb-corp > /dev/null
docker run -d --privileged --name kb-dc --hostname dc1 --network kb-corp --ip 172.29.7.10 -e ADMINPW -e USERPW -v "$PWD/dc.sh:/t.sh:ro" kb-network bash /t.sh > /dev/null
for _ in $(seq 60); do ! docker logs kb-dc 2>&1 | grep -q '^ready' || break; sleep 1; done
docker logs kb-dc 2>&1 | grep -q '^ready' || { echo 'WRONG the domain for the test did not start:'; docker logs kb-dc 2>&1 | tail -n 12; exit 1; }
docker run --rm --privileged --hostname megabyte --network kb-corp --dns 172.29.7.10 --dns-search corp.test -e ADMINPW -e USERPW \
    -v "$PWD/client.sh:/t.sh:ro" -v "$kb:/k:ro" kb-network bash /t.sh || rc=1
exit $rc
