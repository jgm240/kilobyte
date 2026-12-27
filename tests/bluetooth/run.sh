#!/bin/bash
# Sound over Bluetooth, without a radio: the kernel gets two pretended adapters
# (btvirt). One belongs to this computer (BlueZ), the other to pretended
# headphones (Bumble), which keep what they hear. Once with BlueALSA (PCs) and
# once with PipeWire (Macs with Apple's chips). As root on a Linux computer of
# its own (GitHub's).
set -u
here=$(cd "$(dirname "$0")/../.." && pwd) bad=0
yes_() { if eval "$2"; then echo "ok      $1"; else bad=1; echo "WRONG   $1"; fi; }
modprobe hci_vhci || exit 1
docker build -q -t kb-bt-test "$here/tests/bluetooth" > /dev/null || exit 1
c() { docker exec kb-bt "$@"; }
ann() { docker exec -u ann -e HOME=/home/ann -e XDG_RUNTIME_DIR=/run/user/1000 -e DBUS_SESSION_BUS_ADDRESS=unix:path=/run/user/1000/bus -e KB_LIB=/usr/lib/kilobyte -w /home/ann kb-bt "$@"; }
lib() { ann bash -c ". /usr/lib/kilobyte/lib.sh > /dev/null 2>&1; $1"; }
phones() { # on | off
    c pkill -f bumble-speaker; sleep 1
    [ "$1" = off ] || { c rm -f /tmp/heard.sbc; docker exec -d kb-bt sh -c 'hciconfig hci1 down 2>/dev/null; exec bumble-speaker --codec sbc --output /tmp/heard.sbc --device-config /tmp/phones.json hci-socket:1 > /tmp/phones.log 2>&1'; sleep 4; }
}
# How loud what they heard is (dB; -91 is silence), and how high (Hz).
heard() {
    sleep 1; c sh -c 'ffmpeg -y -loglevel error -f sbc -i /tmp/heard.sbc /tmp/heard.wav 2>/dev/null
        ffmpeg -i /tmp/heard.wav -af volumedetect -f null - 2>&1 | sed -n "s/.*max_volume: \(.*\) dB/\1/p"'
    c python3 -c '
import wave, struct
w = wave.open("/tmp/heard.wav"); n = w.getnchannels(); d = w.readframes(w.getnframes()); s = struct.unpack("<%dh" % (len(d) // 2), d)[::n]
loud = [i for i, v in enumerate(s) if abs(v) > 1500]
s = s[loud[0]:loud[-1]] if loud else []
print(round(sum(1 for a, b in zip(s, s[1:]) if a < 0 <= b) * w.getframerate() / max(len(s), 1)))' 2>/dev/null
}
hears() { local v; mapfile -t v < <(heard); echo "        (${v[*]:-nothing})"; [ -n "${v[1]:-}" ] && [ "${v[1]}" -gt 900 ] && [ "${v[1]}" -lt 1100 ]; }

start() { # start pc | mac
    docker rm -f kb-bt > /dev/null 2>&1
    docker run -d --name kb-bt --network host --privileged --cgroupns=private --tmpfs /run --tmpfs /tmp -e container=docker -v "$here:/src:ro" kb-bt-test /sbin/init > /dev/null
    for _ in $(seq 50); do c systemctl is-system-running 2>/dev/null | grep -qE 'running|degraded' && break; sleep 0.2; done
    c bash -c 'mkdir -p /etc/kilobyte /usr/share/kilobyte; cp -r /src/rootfs/usr/lib/kilobyte /usr/lib/; cp -r /src/rootfs/usr/share/kilobyte /usr/share/
        echo "{\"name\": \"Testphones\", \"address\": \"00:AA:01:01:00:24\", \"class_of_device\": 2360340, \"keystore\": \"JsonKeyStore\"}" > /tmp/phones.json
        ffmpeg -loglevel error -y -f lavfi -i sine=frequency=1000:duration=4:sample_rate=44100 -af volume=12dB -ac 2 /tmp/tone.wav'
    docker exec -d kb-bt btvirt -l2
    sleep 2
    if [ "$1" = mac ]; then
        c systemctl disable --now bluealsa.service 2>/dev/null
        # (nobody sits at this computer; at a real one, somebody does)
        c bash -c 'mkdir -p /etc/wireplumber/wireplumber.conf.d; echo "wireplumber.profiles = { main = { monitor.bluez.seat-monitoring = disabled } }" > /etc/wireplumber/wireplumber.conf.d/50-test.conf'
        c loginctl enable-linger ann; sleep 3
        ann systemctl --user start pipewire.socket pipewire wireplumber; sleep 2
    else
        c systemctl --global mask pipewire.socket pipewire.service wireplumber.service pipewire-pulse.socket 2>/dev/null
        c mv /usr/share/alsa/alsa.conf.d/99-pipewire-default.conf /root/
        c systemctl restart bluealsa
    fi
    phones on
    c bash -c 'bluetoothctl power on; bluetoothctl pairable on' > /dev/null
}

for kind in ${1:-pc mac}; do
    echo "=== $kind"
    start $kind
    mac=
    for _ in 1 2 3; do
        c bluetoothctl --timeout 8 scan on > /dev/null 2>&1
        mac=$(c bluetoothctl devices | awk '/Testphones/ {print $2}'); [ -z "$mac" ] || break
    done
    yes_ "the headphones are found" '[ -n "$mac" ]'
    if [ -z "$mac" ]; then c bluetoothctl list; c cat /tmp/phones.log | tail -20; c hciconfig -a 2>&1 | head -20; continue; fi
    c timeout 25 bash -c "bluetoothctl --agent NoInputNoOutput pair $mac; bluetoothctl trust $mac; bluetoothctl connect $mac" > /tmp/pair.log 2>&1
    sleep 2
    yes_ "they are connected" 'c bluetoothctl info $mac | grep -q "Connected: yes"' || true
    c bluetoothctl info "$mac" | grep -q 'Connected: yes' || { tail -20 /tmp/pair.log; c tail -20 /tmp/phones.log; }
    yes_ "they can play sound" 'c bluetoothctl info $mac | grep -qi 0000110b'
    yes_ "sound goes to them" 'lib "kb_sound_to $mac"'
    ann timeout 15 aplay -q /tmp/tone.wav; echo "        (aplay: $?)"
    yes_ "they hear it" hears
    lib 'kb_volume set 40'; v=$(lib 'kb_volume get'); echo "        (volume: $v)"
    yes_ "their loudness is known and can be set" '[ "${v:-0}" -ge 37 ] && [ "$v" -le 43 ]'
    phones off
    for _ in $(seq 30); do c bluetoothctl info "$mac" | grep -q 'Connected: no' && break; sleep 0.5; done
    lib kb_status > /dev/null
    yes_ "switched off, they do not keep the sound" '! ann grep -qs bluealsa /home/ann/.asoundrc'
    phones on; c timeout 20 bluetoothctl connect "$mac" > /dev/null 2>&1; sleep 3
    lib kb_status > /dev/null
    ann timeout 15 aplay -q /tmp/tone.wav
    yes_ "back again, they hear it again" hears
    [ $bad = 0 ] || { echo "--- what was said"; c journalctl --no-pager -n 60 -u bluetooth -u bluealsa | cut -c1-200; ann journalctl --user --no-pager -n 30 2>/dev/null | cut -c1-200; ann wpctl status 2>/dev/null | head -40; ann amixer scontents 2>&1 | head -10; c tail -15 /tmp/phones.log; }
done
docker rm -f kb-bt > /dev/null
[ $bad = 0 ] && echo "ALL OK"
exit $bad
