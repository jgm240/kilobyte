#!/bin/bash
# The login screen on a whole computer (QEMU), typed at like by somebody:
#
#   tests/login/pc.sh MEGABYTE.iso COMPILED-MEGABYTE OUT-DIR
#
# Needs qemu-system-x86_64, socat, xorriso, mtools; quick only with /dev/kvm.
set -uo pipefail
iso=$1 mega=$2 out=$3 here=$(cd "$(dirname "$0")/../.." && pwd)
mkdir -p "$out"; T=$(mktemp -d); sock=$T/monitor serial=$out/serial.txt; bad=0; : > "$serial"
word=$(python3 -c 'import random, string; print("".join(random.choices(string.ascii_lowercase, k=10)))')
xorriso -osirrox on -indev "$iso" -extract /live/vmlinuz "$T/k" -extract /live/initrd.img "$T/i" 2> /dev/null
tar -C "$here/rootfs" --owner=0 --group=0 -cf "$T/lib.tar" usr/lib/kilobyte usr/share/kilobyte
printf '%s' "$word" > "$T/word"
truncate -s 128M "$T/disk"; mkfs.vfat -n KBRUN "$T/disk" > /dev/null
mcopy -i "$T/disk" "$T/lib.tar" "$T/word" ::; mcopy -i "$T/disk" "$mega" ::megabyte; mcopy -i "$T/disk" "$here/tests/login/pc-inside.sh" ::run.sh
kvm=(); [ ! -w /dev/kvm ] || kvm=(-enable-kvm -cpu host)
qemu-system-x86_64 "${kvm[@]}" -m 3072 -smp 2 -cdrom "$iso" -vga std -display none -monitor "unix:$sock,server,nowait" -qmp "unix:$T/qmp,server,nowait" \
    -usb -device usb-tablet -serial "file:$serial" -drive "file=$T/disk,format=raw,if=virtio" -kernel "$T/k" -initrd "$T/i" \
    -append "boot=live consoleblank=0 console=ttyS0 console=tty0 quiet loglevel=3 vt.global_cursor_default=0" &
vm=$!; trap 'kill $vm 2>/dev/null; rm -rf "$T"' EXIT
monitor() { echo "$1" | socat - "UNIX-CONNECT:$sock" > /dev/null || true; }
keys() { local k; for k in "$@"; do monitor "sendkey $k"; sleep 0.1; done; }
words() { local i c; for ((i = 0; i < ${#1}; i++)); do c=${1:i:1}; case $c in " ") c=spc ;; /) c=slash ;; .) c=dot ;; -) c=minus ;; ";") c=semicolon ;; \$) c=shift-4 ;; _) c=shift-minus ;; [A-Z]) c=shift-${c,,} ;; esac; keys "$c"; done; }
click() { # click X Y OF-WIDTH OF-HEIGHT: with the tablet, which only QMP can move
    python3 - "$T/qmp" "$@" <<'P'
import json, socket, sys, time
x, y, w, h = map(int, sys.argv[2:])
s = socket.socket(socket.AF_UNIX); s.connect(sys.argv[1]); f = s.makefile("rw")
def do(name, **a):
    f.write(json.dumps({"execute": name, "arguments": a}) + "\n"); f.flush()
    while "return" not in (r := json.loads(f.readline())):
        if "error" in r: sys.exit(str(r))
f.readline(); do("qmp_capabilities")
do("input-send-event", events=[{"type": "abs", "data": {"axis": a, "value": v}} for a, v in (("x", x * 32767 // w), ("y", y * 32767 // h))])
time.sleep(0.4)
for down in (True, False):
    do("input-send-event", events=[{"type": "btn", "data": {"down": down, "button": "left"}}]); time.sleep(0.2)
P
}
shot() { monitor "screendump $out/$1.ppm"; sleep 0.5; }
state() { tr -d '\r' < "$serial" | grep -a '^STATE' | tail -n 1; }
ok() { if eval "$2"; then echo "ok    $1"; else echo "WRONG $1: $(state)"; bad=1; shot "wrong-$bad-$RANDOM"; fi; }
until_() { local i; for ((i = 0; i < $1; i++)); do case $(state) in "STATE "*" $2 "*) return 0 ;; esac; sleep 1; done; return 1; }

for i in $(seq 90); do sleep 1; tr -d '\0' < "$serial" | grep -qa "login:" && break; [ "$i" -lt 45 ] || break; done
sleep 12; shot 00-live
keys meta_l; sleep 1.5; words terminal; sleep 1; keys ret; sleep 3
words "sudo mount /dev/vda /mnt; sudo systemd-run bash /mnt/run.sh"; keys ret
ok "the login screen comes" 'until_ 60 asks'
sleep 4; shot 01-login
ok "after the animation" 'grep -qa "SPLASH [1-9]" "$serial"'
ok "nobody is logged in" '! state | grep -q "ann\|user"'
words "nonsense"; keys ret; sleep 3; shot 02-wrong
ok "a wrong password does not help" 'state | grep -q " asks " && ! state | grep -q ann'
sleep 3; words "$word"; keys ret; sleep 3
ok "nor does Ann's for somebody else" 'state | grep -q " asks " && ! state | grep -q ann'
sleep 4; keys right; words "$word"; shot 03-typed; keys ret
ok "the right one does" 'until_ 30 ann'
sleep 12; shot 04-desktop
ok "it is Ann who is logged in" 'state | grep -q "ann .*last:ann"'
keys meta_l; sleep 1.5; words terminal; sleep 1; keys ret; sleep 3; words 'id -un; kill $KB_DESK_PID'; shot 05-terminal; keys ret
ok "after logging out it asks again" 'until_ 30 asks'
sleep 3; shot 06-again
keys ctrl-alt-f2; sleep 4; shot 07-console2; keys ctrl-alt-f1; sleep 3; shot 08-back
ok "it is still there after another console" 'state | grep -q " asks "'
# "Text login" at the bottom
read -r _ size _ < <(head -c 40 "$out/08-back.ppm" | tr '\n' ' '); w=$size; h=$(head -c 40 "$out/08-back.ppm" | tr '\n' ' ' | cut -d ' ' -f 3)
click $((w - 250)) $((h - 28)) "$w" "$h"
ok "the text login, when it is asked for" 'until_ 20 text'
sleep 3; shot 10-text
words ann; keys ret; sleep 2; words "$word"; keys ret
ok "which works, too" 'until_ 30 ann'
sleep 8; shot 11-desktop
for f in "$out"/*.ppm; do ffmpeg -loglevel error -y -i "$f" "${f%.ppm}.png" && rm "$f"; done
[ $bad = 0 ] && echo "All right." || { tr -d '\r' < "$serial" | tail -n 30; }
exit $bad
