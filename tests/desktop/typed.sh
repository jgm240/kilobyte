#!/bin/bash
# The desktop without an X server: X programs that are typed into the Terminal
# get windows all the same (megabyte/src/gate.rs). In a container (run.sh).
set -u
bad=0
yes_() { if eval "$2"; then echo "ok      $1"; else bad=1; echo "WRONG   $1"; fi; }
if [ "$(id -u)" = 0 ]; then
    install -m 755 /megabyte /usr/bin/megabyte; ln -s /src/rootfs/usr/lib/kilobyte /usr/lib/kilobyte; ln -s /src/rootfs/usr/share/kilobyte /usr/share/kilobyte
    install -m 755 /src/rootfs/usr/bin/kilobyte /usr/bin/kilobyte; mkdir -p /etc/kilobyte; echo megabyte > /etc/kilobyte/variant
    useradd -m -s /bin/bash ann; useradd -m -s /bin/bash eve; install -d -o ann /home/ann/.config /home/ann/.config/megabyte
    printf 'hints=0\ntips=0\nwelcomed=1\nsounds=0\n' > /home/ann/.config/megabyte/settings; chown -R ann /home/ann
    su ann -c "PYTHONDONTWRITEBYTECODE=1 bash $0" & wait $!; rc=$?
    exit $rc
fi
export HOME=/home/ann; cd "$HOME" || exit 1; unset DISPLAY
for c in "#12b886 one" "#c92a86 two"; do set -- $c; cat > "/tmp/$2.py" <<P
import os, tkinter as t
w = t.Tk(className="$2"); w.title("$2"); w.geometry("400x300"); w.configure(bg="$1")
open("/tmp/$2.display", "w").write(os.environ["DISPLAY"]); w.after(20000, w.destroy); w.mainloop()
P
done
cat > /tmp/script <<'S'
size 1280 800
login
start Terminal
wait 1500
type xdpyinfo > /tmp/info; echo $DISPLAY > /tmp/d; ls -l /tmp/.X11-unix > /tmp/ls
key enter
wait 6000
dump
type python3 /tmp/one.py & python3 /tmp/two.py &
key enter
wait 6000
shot /tmp/a.png
dump
S
timeout 60 megabyte --script /tmp/script > /tmp/said 2>&1
grep -E '^\[|^ *(one|two)|mb:x' /tmp/said | head -20
count() { ffmpeg -loglevel error -i /tmp/a.png -f rawvideo -pix_fmt rgb24 - | python3 -c 'import sys; d = sys.stdin.buffer.read(); c = bytes.fromhex(sys.argv[1]); print(d.count(c))' "$1"; }
yes_ "both programs have a window ($(count 12b886), $(count c92a86) points)" '[ "$(count 12b886)" -gt 3000 ] && [ "$(count c92a86)" -gt 5000 ]'
yes_ "they knew where to look: $(cat /tmp/one.display)" 'grep -qE "^:[789][0-9]$" /tmp/one.display'
yes_ "one without a window works, too" 'grep -q "^name of display" /tmp/info'
yes_ "and gets no empty window" '! grep -q "xdpyinfo running\|xdpyinfo program\|ended without" /tmp/said'
yes_ "nobody else may knock there" 'grep -q "^srw------- .* X[789][0-9]$" /tmp/ls'
yes_ "nothing is left behind" '[ -z "$(ls /tmp/.X11-unix 2> /dev/null)" ]'
cp /tmp/a.png /shots/typed.png 2> /dev/null
[ $bad = 0 ] && echo "All right." || tail -n 30 /tmp/said | cut -c1-300
exit $bad
