#!/bin/bash
# Pictures of the screen and what was copied, on a real X server and with a
# program that is not Megabyte's: is its window in the picture, does the picture
# reach others, does what was copied earlier get into its field? In a container
# (run.sh), /megabyte is the compiled desktop, /src the source.
set -u
bad=0
ok() { if [ "$2" = "$3" ]; then echo "ok      $1"; else bad=1; echo "WRONG   $1: \"$2\", not \"$3\""; fi; }
yes_() { if eval "$2"; then echo "ok      $1"; else bad=1; echo "WRONG   $1"; fi; }
if [ "$(id -u)" = 0 ]; then
    install -m 755 /megabyte /usr/bin/megabyte; ln -s /src/rootfs/usr/lib/kilobyte /usr/lib/kilobyte; ln -s /src/rootfs/usr/share/kilobyte /usr/share/kilobyte
    install -m 755 /src/rootfs/usr/bin/kilobyte /usr/bin/kilobyte; mkdir -p /etc/kilobyte; echo megabyte > /etc/kilobyte/variant
    useradd -m -s /bin/bash ann; install -d -o ann /home/ann/.config /home/ann/.config/megabyte /home/ann/Pictures
    printf 'hints=0\ntips=0\nwelcomed=1\nsounds=0\n' > /home/ann/.config/megabyte/settings; chown -R ann /home/ann
    exec su ann -c "PYTHONDONTWRITEBYTECODE=1 bash $0"
fi
export HOME=/home/ann DISPLAY=:5; cd "$HOME" || exit 1
Xvfb :5 -screen 0 1280x800x24 -ac > /dev/null 2>&1 & sleep 1
megabyte --x full > /tmp/mb.log 2>&1 & sleep 3
# A window full of one colour that nothing else here has, with a field to type in.
cat > /tmp/guest.py <<'P'
import tkinter as t
w = t.Tk(className="Guest"); w.title("Guest"); w.geometry("500x300"); w.configure(bg="#12b886")
e = t.Entry(w); e.pack(side="bottom", fill="x"); e.focus_force()
def say(*_):
    open("/tmp/field", "w").write(e.get()); w.after(100, say)
say(); w.mainloop()
P
python3 /tmp/guest.py & sleep 2.5
newest() { ls -t Pictures/*.png 2> /dev/null | head -n 1; }
shot() { # shot KEYS...: the picture that comes of it
    local before; before=$(ls Pictures | wc -l)
    xdotool "$@"
    for _ in $(seq 60); do [ "$(ls Pictures | wc -l)" -gt "$before" ] && break; sleep 0.1; done; sleep 0.4; newest
}
size() { ffprobe -loglevel error -show_entries stream=width,height -of csv=p=0 "$1"; }
green() { # how many of a hundred pixels have the colour of that window
    ffmpeg -loglevel error -i "$1" -f rawvideo -pix_fmt rgb24 - | python3 -c 'import sys; d = sys.stdin.buffer.read(); print(d.count(bytes((0x12, 0xb8, 0x86))) * 300 // max(1, len(d)))'
}
a=$(shot key Print)
ok "the whole screen" "$(size "$a")" 1280,800
yes_ "with the window of the other program in it ($(green "$a") %)" '[ "$(green "$a")" -ge 10 ]'
b=$(shot key alt+Print); s=$(size "$b")
yes_ "that window alone ($s, $(green "$b") %)" '[ "$(green "$b")" -ge 75 ] && [ "${s%,*}" -ge 500 ] && [ "${s%,*}" -le 520 ]'
# a part: into the middle of that window
eval "$(xdotool search --name '^Guest$' getwindowgeometry --shell | grep -E '^(X|Y)=')"
xdotool key shift+Print; sleep 0.8
yes_ "the screen stands still, the programs are hidden" '[ -z "$(xdotool search --onlyvisible --name "^Guest$" 2> /dev/null)" ]'
xdotool mousemove $((X + 50)) $((Y + 40)) mousedown 1 mousemove $((X + 100)) $((Y + 90)) mousemove $((X + 249)) $((Y + 139)); sleep 0.2
c=$(shot mouseup 1)
ok "a part of it" "$(size "$c") $(green "$c")" "200,100 100"
sleep 0.4; yes_ "and they are back" '[ -n "$(xdotool search --onlyvisible --name "^Guest$" 2> /dev/null)" ]'
echo "--- others get the picture"
ok "they are told that it is one" "$(timeout 5 xclip -o -selection clipboard -t TARGETS | grep -c image/png)" 1
timeout 10 xclip -o -selection clipboard -t image/png > /tmp/got.png; yes_ "it is the same" 'cmp -s /tmp/got.png "$c"'
# a large one, which goes in pieces
python3 - <<'P'
import random, tkinter as t
P
cat > /tmp/noise.py <<'P'
import random, tkinter as t
w = t.Tk(className="Noise"); w.title("Noise"); w.geometry("700x500"); random.seed(1)
i = t.PhotoImage(width=700, height=500)
i.put(" ".join("{" + " ".join("#%06x" % random.getrandbits(24) for _ in range(700)) + "}" for _ in range(500)))
t.Label(w, image=i, bd=0).pack(); w.mainloop()
P
python3 /tmp/noise.py & n=$!; sleep 3
d=$(shot key Print); timeout 20 xclip -o -selection clipboard -t image/png > /tmp/got.png
yes_ "a large one as well ($(stat -c %s "$d") bytes)" '[ "$(stat -c %s "$d")" -gt 600000 ] && cmp -s /tmp/got.png "$d"'
kill $n; sleep 1
echo "--- what was copied"
for t in first second third; do printf %s "$t" | xclip -i -selection clipboard; sleep 0.5; done
yes_ "text counts again" '[ "$(timeout 5 xclip -o -selection clipboard)" = third ]'
xdotool mousemove $((X + 100)) $((Y + 290)) click 1; sleep 0.4
xdotool key super+v; sleep 0.5; xdotool key Down Down Return; sleep 1
ok "an earlier one gets into the field of the other program" "$(cat /tmp/field)" first
ok "and is the newest now" "$(timeout 5 xclip -o -selection clipboard)" first
# a password manager
cat > /tmp/secret.py <<'P'
import tkinter as t
w = t.Tk(); w.withdraw()
w.selection_handle(lambda o, n: "hunter2"[int(o):int(o) + int(n)], selection="CLIPBOARD", type="UTF8_STRING")
w.selection_handle(lambda o, n: "secret"[int(o):int(o) + int(n)], selection="CLIPBOARD", type="x-kde-passwordManagerHint")
w.selection_own(selection="CLIPBOARD"); w.after(2500, w.destroy); w.mainloop()
P
python3 /tmp/secret.py; sleep 0.3
yes_ "a password is written nowhere" '! grep -rqs hunter2 .cache .config'
xdotool key super+v; sleep 0.4; e=$(shot key Print); xdotool key Escape
echo "        (look at $e)"; cp "$e" /shots/clips.png 2> /dev/null; cp "$a" /shots/all.png 2> /dev/null
xdotool key super+v; sleep 0.4; xdotool key Return; sleep 0.8
yes_ "and is not in the list" '! grep -q hunter2 /tmp/field'
yes_ "the desktop still runs" 'pgrep -x megabyte > /dev/null'
[ $bad = 0 ] && echo "All right." || tail -n 20 /tmp/mb.log
exit $bad
