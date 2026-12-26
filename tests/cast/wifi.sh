#!/bin/bash
# The same over Wi-Fi Direct: two computers (containers with systemd) with a
# pretended Wi-Fi adapter each (mac80211_hwsim), which hear each other. All of
# it is what the image has: wpa_supplicant, networkd with Kilobyte's settings,
# the sound card that is a pipe. As root on a Linux computer of its own (GitHub's).
set -u
here=$(cd "$(dirname "$0")/../.." && pwd) bad=0
ok() { if [ "$2" = "$3" ]; then echo "ok      $1"; else bad=1; echo "WRONG   $1: \"$2\", not \"$3\""; fi; }
yes_() { if eval "$2"; then echo "ok      $1"; else bad=1; echo "WRONG   $1"; fi; }
modprobe mac80211_hwsim radios=2 || exit 1
# (as kb-root does it)
modprobe snd-aloop index=7 id=Screen pcm_substreams=1 2> /dev/null || true
SOUND=1; [ -d /proc/asound/Screen ] || { SOUND=0; echo "(this kernel has no snd-aloop: without sound)"; }
phys=($(ls /sys/class/ieee80211))
i=0
for c in desk tv; do
    docker run -d --name kb-$c --hostname $c --network none --privileged --cgroupns=private --tmpfs /run --tmpfs /tmp \
        -e container=docker -v "$here:/src:ro" kb-cast-test /sbin/init > /dev/null
    for _ in $(seq 50); do docker exec kb-$c systemctl is-system-running 2>/dev/null | grep -qE 'running|degraded' && break; sleep 0.2; done
    docker exec kb-$c bash -c '
        R=/src/rootfs; mkdir -p /usr/lib/kilobyte /etc/kilobyte /run/user/1000 /etc/wpa_supplicant /etc/alsa/conf.d
        # (the services of a device are not waited for: it comes later here)
        sed "/^Requires=/d; /^After=/d" /usr/lib/systemd/system/wpa_supplicant@.service > /etc/systemd/system/wpa_supplicant@.service; systemctl daemon-reload
        cp -r $R/usr/lib/kilobyte/{py,kb-root,wifi-up} /usr/lib/kilobyte/; cp $R/etc/systemd/network/* /etc/systemd/network/
        cp $R/etc/alsa/conf.d/60-kilobyte-screen.conf /etc/alsa/conf.d/; install -m 440 $R/etc/sudoers.d/kilobyte /etc/sudoers.d/
        chown ann /run/user/1000; systemctl restart systemd-networkd'
    iw phy "${phys[i]}" set netns "$(docker inspect -f '{{.State.Pid}}' kb-$c)"; i=$((i + 1))
    docker exec kb-$c bash -c 'udevadm trigger --subsystem-match=net --action=add; udevadm settle -t 10; /usr/lib/kilobyte/wifi-up'
done
sleep 1
docker exec kb-desk ls /run/wpa_supplicant | grep -q . || { echo "WRONG   wpa_supplicant does not run"; docker exec kb-desk journalctl --no-pager -n 30; docker rm -f kb-desk kb-tv > /dev/null; exit 1; }
on() { local c=$1; shift; docker exec -u ann -e HOME=/home/ann -e XDG_RUNTIME_DIR=/run/user/1000 -e DISPLAY=:5 -e KB_CAST_INTENT="${INTENT:-7}" kb-$c "$@"; }
cast() { local c=$1; shift; on "$c" python3 /usr/lib/kilobyte/py/cast.py "$@" 2>/dev/null; }
until_() { for _ in $(seq "${3:-80}"); do [ "$(cast "$1" status | cut -f 1)" = "$2" ] && return 0; sleep 0.1; done; echo "        ($1: $(cast "$1" status))"; return 1; }
on desk bash -c 'ffmpeg -loglevel error -f lavfi -i color=red:640x400 -f lavfi -i color=lime:640x400 -f lavfi -i color=blue:640x400 -f lavfi -i color=white:640x400 \
    -filter_complex "[0][1]hstack[x];[2][3]hstack[y];[x][y]vstack" -frames:v 1 /tmp/p.png; (Xvfb :5 -screen 0 1280x800x24 > /dev/null 2>&1 &); sleep 1
    (ffplay -loglevel error -noborder -left 0 -top 0 -loop 0 /tmp/p.png > /dev/null 2>&1 &)'

echo "--- finding"
docker exec kb-tv ls /run/wpa_supplicant; docker exec kb-tv networkctl --no-pager list
cast tv receive; until_ tv waiting
ok "the receiver waits, with Wi-Fi" "$(cast tv status | cut -f 1,3)" "$(printf 'waiting\twifi')"
f=$(cast desk find 10); echo "$f"
[ -n "$f" ] || { echo "WRONG   nothing was found. What the desk heard:"; on desk python3 /usr/lib/kilobyte/py/cast.py find 10 2>&1 | cut -c1-500
    echo "== tv"; docker exec kb-tv tail -n 20 /home/ann/.cache/kb-cast.log | cut -c1-300; for c in desk tv; do docker exec kb-$c iw dev; docker exec kb-$c journalctl --no-pager -n 15 -u 'wpa_supplicant@*'; done; docker rm -f kb-desk kb-tv > /dev/null; exit 1; }
ok "it is found" "$(echo "$f" | awk -F'\t' '$1 == "wifi" {print $3}')" Tv
a=$(echo "$f" | awk -F'\t' '$1 == "wifi" {print $2}')

# The one that receives leads the connection (as with telephones), and then
# the one that sends (as with Windows).
for INTENT in 7 0; do
    export INTENT; echo "--- the picture, $([ $INTENT = 7 ] && echo "the receiver leads" || echo "the sender may lead")"
    cast tv stop; cast tv receive; until_ tv waiting
    [ $INTENT = 7 ] || on desk sed 's/group(wpa, address, pin, 0)/group(wpa, address, pin, 15)/' /usr/lib/kilobyte/py/cast.py | docker exec -i kb-desk tee /tmp/c > /dev/null
    [ $INTENT = 7 ] || docker exec kb-desk cp /tmp/c /usr/lib/kilobyte/py/cast.py
    cast desk send wifi "$a" Tv quality=720 sound=$SOUND; until_ tv ask
    ok "the name of who asks" "$(cast tv status)" "$(printf 'ask\tDesk')"
    cast tv answer yes; until_ tv show 100 || { for c in desk tv; do docker exec kb-$c networkctl --no-pager list; for i in $(docker exec kb-$c ls /sys/class/net | grep p2p-wlan); do docker exec kb-$c networkctl --no-pager status "$i"; done; done; }
    on tv bash -c "timeout 12 cat $(cast tv status | cut -f 2) > /tmp/$INTENT.ts" &
    until_ desk on; ok "it says so" "$(cast desk status)" "$(printf 'on\tTv\t1280 × 720')"
    [ $SOUND = 1 ] || sleep 5
    [ $SOUND = 0 ] || on desk bash -c "ffmpeg -loglevel error -y -f lavfi -i sine=frequency=1000:duration=5:sample_rate=48000 -af volume=12dB -ac 2 /tmp/tone.wav; aplay -q /tmp/tone.wav"
    docker exec kb-desk ip -4 -br addr; docker exec kb-tv ip -4 -br addr
    yes_ "no way to the Internet comes from it" '[ -z "$(docker exec kb-desk ip route show default; docker exec kb-tv ip route show default)" ]'
    cast desk stop; wait %% 2>/dev/null; until_ tv waiting
    ok "picture and sound" "$(on tv ffprobe -loglevel fatal -show_entries stream=codec_name,width,height,sample_rate -of csv=p=0 /tmp/$INTENT.ts | grep . | sort -u | paste -sd ' ')" "$([ $SOUND = 0 ] || echo "aac,48000 ")h264,1280,720"
    ok "the colours of the quarters" "$(on tv bash -c "ffmpeg -loglevel fatal -y -sseof -1 -i /tmp/$INTENT.ts -update 1 -vf scale=1280:720,format=rgb24 -f rawvideo /tmp/raw; python3 -c '
d = open(\"/tmp/raw\", \"rb\").read()[-1280 * 720 * 3:]
print(\" \".join(\"\".join(str(int(v > 128)) for v in d[(y * 1280 + x) * 3:][:3]) for x, y in ((400, 180), (880, 180), (400, 540), (880, 540))))'")" "100 010 001 111"
    [ $SOUND = 0 ] || hz=$(on tv bash -c "ffmpeg -loglevel fatal -i /tmp/$INTENT.ts -map 0:a -ac 1 -f s16le - | python3 -c '
import array, sys
d = array.array(\"h\", sys.stdin.buffer.read()); best = 0
for i in range(0, len(d) - 48000, 24000):
    p = d[i:i + 48000]
    if max(p) > 3000: best = max(best, sum(1 for a, b in zip(p, p[1:]) if a < 0 <= b))
print(best)'")
    [ $SOUND = 0 ] || yes_ "the tone of 1000 Hz is heard ($hz)" '[ "${hz:-0}" -gt 950 ] && [ "${hz:-0}" -lt 1050 ]'
    ok "the connection is gone" "$(sleep 1; docker exec kb-desk ls /sys/class/net | grep -c p2p-wlan)" 0
    yes_ "sound is here again" '! on desk test -e /run/user/1000/kb-cast/asound.conf'
done
if [ $bad = 0 ]; then echo "All right."; else for c in desk tv; do echo "== $c"; on $c tail -n 60 /home/ann/.cache/kb-cast.log | cut -c1-260; docker exec kb-$c journalctl --no-pager -n 25 -u systemd-networkd -u 'wpa_supplicant@*' | cut -c1-200; done; fi
exit $bad
