#!/bin/bash
# kb-session with desktops made up for it, and with a real one (IceWM) on a real
# X server without a screen: tests/session/run.sh, needs Docker.
cd "$(dirname "$0")/../.." || exit 1
docker build -q -t kb-session - > /dev/null <<'D' || exit 1
FROM debian:trixie
RUN apt-get update -q && DEBIAN_FRONTEND=noninteractive apt-get install -y -q --no-install-recommends python3 xinit xvfb x11-utils x11-common icewm procps >/dev/null
D
docker run --rm -v "$PWD/tests/session/t.sh:/t.sh:ro" -v "$PWD/rootfs:/r:ro" kb-session bash /t.sh
