#!/bin/bash
# A screen is shown somewhere else over the network, with the real sender and
# the real receiver of py/cast.py: does the same picture arrive? In a container
# with ffmpeg, Xvfb, iproute2 and x11-utils; see run.sh.
set -u
C="python3 /src/rootfs/usr/lib/kilobyte/py/cast.py" bad=0
ok() { if [ "$2" = "$3" ]; then echo "ok      $1"; else bad=1; echo "WRONG   $1: \"$2\", not \"$3\""; fi; }
yes_() { if eval "$2"; then echo "ok      $1"; else bad=1; echo "WRONG   $1"; fi; }
export HOME=/tmp/home KB_CAST_SELF=1; mkdir -p $HOME /tmp/a /tmp/b /tmp/wpa-none
export KB_CAST_WPA=/tmp/wpa-none
here() { XDG_RUNTIME_DIR=/tmp/a DISPLAY=:5 "$@"; }      # the computer that sends
there() { XDG_RUNTIME_DIR=/tmp/b HOME=/tmp/home-b "$@"; }     # and the one that receives
mkdir -p /tmp/home-b
until_() { # until_ here|there STATE: wait for it
    for _ in $(seq 120); do [ "$($1 $C status | cut -f 1)" = "$2" ] && return 0; sleep 0.1; done
    echo "        ($1: $($1 $C status))"; return 1
}

# The screen: red, green, blue and white quarters.
ffmpeg -loglevel error -f lavfi -i "color=red:640x400[a];color=lime:640x400[b];color=blue:640x400[c];color=white:640x400[d];[a][b]hstack[x];[c][d]hstack[y];[x][y]vstack" -frames:v 1 /tmp/p.png 2>/dev/null ||
ffmpeg -loglevel error -f lavfi -i color=red:640x400 -f lavfi -i color=lime:640x400 -f lavfi -i color=blue:640x400 -f lavfi -i color=white:640x400 \
    -filter_complex "[0][1]hstack[x];[2][3]hstack[y];[x][y]vstack" -frames:v 1 /tmp/p.png
Xvfb :5 -screen 0 1280x800x24 > /dev/null 2>&1 &
sleep 1
DISPLAY=:5 ffplay -loglevel error -noborder -left 0 -top 0 -loop 0 /tmp/p.png > /dev/null 2>&1 &
sleep 1.5
colours() { # colours FILE W H: the middle of each quarter of the last picture, as r, g, b, w or .
    ffmpeg -loglevel error -y -sseof -1 -i "$1" -update 1 -vf "scale=1280:720,format=rgb24" -f rawvideo /tmp/raw 2>/dev/null || { echo none; return; }
    python3 - "$1" <<'P'
d = open("/tmp/raw", "rb").read()[-1280 * 720 * 3:]
out = ""
for x, y in ((400, 180), (880, 180), (400, 540), (880, 540), (20, 360)):
    c = d[(y * 1280 + x) * 3:][:3]
    out += {(1, 0, 0): "r", (0, 1, 0): "g", (0, 0, 1): "b", (1, 1, 1): "w", (0, 0, 0): "."}.get(tuple(int(v > 128) for v in c), "?")
print(out)
P
}

echo "--- finding"
ok "nothing goes on" "$(here $C status)" "$(printf 'off\t')"
there $C receive; until_ there waiting; ok "the receiver waits" "$(there $C status | cut -f 1)" waiting
f=$(here $C find 3); echo "$f" | tr '\t' '|'
ok "it is found by its name" "$(echo "$f" | awk -F'\t' '$1 == "lan" {print $3}' | sort -u)" "$(hostname | sed 's/./\U&/')"
yes_ "and that there is no Wi-Fi is said" 'echo "$f" | grep -q "^!.wifi.Wi-Fi is off"'
ip=$(echo "$f" | awk -F'\t' '$1 == "lan" {print $2; exit}')

echo "--- somebody says no"
here $C send lan "$ip" "Living room" sound=0; until_ there ask
ok "the name of who asks" "$(there $C status)" "$(printf 'ask\t%s' "$(hostname | sed 's/./\U&/')")"
there $C answer no; until_ there waiting; ok "it goes on waiting" "$(there $C status | cut -f 1)" waiting
yes_ "nothing was shown" '! grep -q "RTSP" /tmp/home-b/.cache/kb-cast.log'
here $C stop; ok "stopped" "$(here $C status)" "$(printf 'off\t')"

for q in 720 1080; do
    echo "--- the picture, $q"
    here $C send lan "$ip" "Living room" sound=0 quality=$q; until_ there ask; there $C answer yes
    until_ there show; file=$(there $C status | cut -f 2)
    timeout 9 cat "$file" > /tmp/$q.ts &
    until_ here on; ok "it says so" "$(here $C status)" "$(printf 'on\tLiving room\t%s' "$([ $q = 720 ] && echo '1280 × 720' || echo '1920 × 1080')")"
    sleep 6; here $C stop; until_ there waiting; wait %% 2>/dev/null
    ok "the size" "$(ffprobe -loglevel error -select_streams v -show_entries stream=width,height,profile -of csv=p=0 /tmp/$q.ts | head -n 1)" "$([ $q = 720 ] && echo 'Constrained Baseline,1280,720' || echo 'Constrained Baseline,1920,1080')"
    ok "the colours of the quarters, black beside them" "$(colours /tmp/$q.ts)" "rgbw."
    n=$(ffprobe -loglevel error -count_packets -select_streams v -show_entries stream=nb_read_packets -of csv=p=0 /tmp/$q.ts | head -n 1)
    yes_ "enough pictures ($n in about 6 s)" '[ "${n:-0}" -gt 90 ]'
    ok "no damage" "$(ffmpeg -loglevel error -i /tmp/$q.ts -f null - 2>&1 | head -n 3)" ""
    ok "the receiver waits again" "$(there $C status | cut -f 1)" waiting
done

echo "--- the viewer closes the window"
here $C send lan "$ip" "Living room" sound=0; until_ there ask; there $C answer yes; until_ there show
timeout 2 cat "$(there $C status | cut -f 2)" > /dev/null; until_ here off
ok "the sender is told" "$(here $C status)" "$(printf 'off\tThe screen ended it.')"
until_ there waiting

echo "--- somebody comes in the middle"
python3 - <<'P'
import sys, time
sys.path.insert(0, "/src/rootfs/usr/lib/kilobyte/py")
import cast
d = open("/tmp/720.ts", "rb").read()
bits = [d[i:i + 1316] for i in range(0, len(d), 1316)]
cut = list(cast.whole(bits[len(bits) // 3:]))
open("/tmp/middle.ts", "wb").write(b"".join(cut))
# nothing that makes sense goes through as it is, after a while; and nothing breaks
assert b"".join(cast.whole([b"nonsense" * 50, b"G" * 1316, b"\x47\x40\x00\x30" + b"\xff" * 184], 0)).startswith(b"nonsense")
assert list(cast.whole([])) == []
P
ok "it begins with a whole picture" "$(ffmpeg -loglevel error -i /tmp/middle.ts -f null - 2>&1 | head -n 3)" ""
ok "and the right one" "$(colours /tmp/middle.ts)" "rgbw."

echo "--- strangers"
here $C send lan "$ip" "Living room" sound=0; until_ there ask; here $C stop; until_ there waiting
ok "whoever gives up is not asked about any more" "$(there $C status | cut -f 1)" waiting
timeout 20 python3 - "$ip" <<'P'
import socket, sys, time
# nonsense on the port for announcements
for b in (b"", b"GET / HTTP/1.0\r\n\r\n", b"\0\0\0\0", b"\0\x05\x01\x01\0", b"\xff\xff\x01\x01" + b"A" * 9000, b"\0\x07\x01\x01\x00\xff\xff"):
    s = socket.create_connection((sys.argv[1], 7250), 3); s.settimeout(0.3)
    try: s.sendall(b); s.recv(10)
    except OSError: pass
    s.close(); time.sleep(0.1)
P
sleep 1; until_ there waiting; ok "nonsense does no harm" "$(there $C status | cut -f 1)" waiting
there $C stop
here $C send lan "$ip" "Nobody" sound=0; until_ here off
ok "nobody there" "$(here $C status)" "$(printf 'off\tNothing there takes wireless pictures. Its program for that has to be open.')"
ok "nothing is left" "$(pgrep -fc 'cast.py|x11grab')$(ls /tmp/b/kb-cast | grep -c picture)" "00"
if [ $bad = 0 ]; then echo "All right."; else echo "== sender"; tail -n 30 $HOME/.cache/kb-cast.log; echo "== receiver"; tail -n 40 /tmp/home-b/.cache/kb-cast.log; fi
exit $bad
