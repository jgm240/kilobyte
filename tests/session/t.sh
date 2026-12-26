export PYTHONDONTWRITEBYTECODE=1
bad=0
ok() { if [ "$2" = "$3" ]; then echo "ok    $1"; else echo "WRONG $1: \"$2\", not \"$3\""; bad=1; fi; }
like() { case $2 in *"$3"*) echo "ok    $1" ;; *) echo "WRONG $1: \"$2\" has no \"$3\""; bad=1 ;; esac; }
mkdir -p /usr/lib/kilobyte /usr/share/wayland-sessions; cp /r/usr/lib/kilobyte/kb-session /usr/lib/kilobyte/
mkdir -p /usr/share/xsessions; mv /usr/share/xsessions /usr/share/real; mkdir /usr/share/xsessions
f() { printf '[Desktop Entry]\nName=%s\nExec=%s\n%s\n' "$2" "$3" "$4" > "/usr/share/$1.desktop"; }
cp /r/usr/share/xsessions/megabyte.desktop /usr/share/xsessions/
f wayland-sessions/good "Good" "/usr/local/bin/good --now %U" "DesktopNames=Good;Better;"
f wayland-sessions/broken "Broken" "/usr/local/bin/broken"
f wayland-sessions/hidden "Hidden" "/usr/local/bin/good" "NoDisplay=true"
f wayland-sessions/gone "Gone" "/usr/bin/not-there"
f wayland-sessions/try "Try" "/usr/local/bin/good" "TryExec=not-there"
cat > /usr/local/bin/good <<'S'
#!/bin/sh
echo "$XDG_SESSION_TYPE $XDG_CURRENT_DESKTOP $DESKTOP_SESSION $* [$KB_MEGABYTE$KILOBYTE$DISPLAY]" >> /tmp/ran
sleep "$(cat /tmp/how-long)"
S
printf '#!/bin/sh\necho no screen here >&2; exit 1\n' > /usr/local/bin/broken; chmod 755 /usr/local/bin/*
sed 's/^SOON = 15 /SOON = 2 /' /usr/lib/kilobyte/kb-session > /usr/lib/kilobyte/quick; chmod 755 /usr/lib/kilobyte/*
useradd -m ann; install -d -m 700 -o ann /run/ann
S="env XDG_RUNTIME_DIR=/run/ann PYTHONDONTWRITEBYTECODE=1 KB_MEGABYTE=1 KILOBYTE=1 DISPLAY=:77 /usr/lib/kilobyte/quick"
A="setpriv --reuid ann --regid ann --clear-groups env HOME=/home/ann $S"
ok "only what can be started" "$($A list | cut -f1-3 | tr '\t\n' '|;')" "wayland:broken|Broken|wayland;wayland:good|Good|wayland;"
ok "Megabyte at first" "$($A chosen)" megabyte
$A login; ok "nothing chosen" $? 0
echo 3 > /tmp/how-long
$A next wayland:good; $A login > /dev/null; ok "once: then Megabyte" $? 0
ok "what it got" "$(cat /tmp/ran)" "wayland Good:Better good --now []"
$A login; ok "only once" "$? $(wc -l < /tmp/ran)" "0 1"
$A always wayland:good; ok "chosen" "$($A chosen)" wayland:good
$A login > /dev/null; ok "always: log out after it" $? 10
$A always x11:nonsense 2> /dev/null; ok "nonsense is not kept" "$($A chosen)" wayland:good
echo 30 > /tmp/how-long; ($A login > /dev/null; echo $? > /tmp/rc) & sleep 1.5
$A login; ok "not twice at once" $? 0
$A back; wait; ok "back to Megabyte" "$(cat /tmp/rc) $($A chosen)" "0 megabyte"
$A always wayland:broken; $A login > /dev/null; ok "one that ends at once: Megabyte" "$? $($A chosen)" "0 megabyte"
like "and it is said why" "$(cat /home/ann/.config/kilobyte/session-trouble)" "Broken ended at once"
like "what it said is kept" "$(cat /home/ann/.cache/kb-session.log)" "no screen here"
rm /home/ann/.config/kilobyte/session-trouble
$A always wayland:good; mv /usr/share/wayland-sessions/good.desktop /tmp/; $A login; ok "one that was removed" "$? $($A chosen)" "0 megabyte"
like "and it is said, too" "$(cat /home/ann/.config/kilobyte/session-trouble)" "not installed any more"
# a real one, on an X server
cp /usr/share/real/*.desktop /usr/share/xsessions/ 2> /dev/null
like "IceWM is found" "$($A list)" "x11:icewm"
printf '#!/bin/sh\nn=$1; exec Xvfb "$n" -screen 0 800x600x24 -nolisten tcp -ac\n' > /usr/local/bin/X; chmod 755 /usr/local/bin/X; mkdir -p /etc/X11/xinit; printf '#!/bin/sh\nexec /usr/local/bin/X "$@"\n' > /etc/X11/xinit/xserverrc; ln -sf /usr/local/bin/X /usr/bin/X
$A next "$($A list | cut -f1 | grep -m1 icewm)"; ($A login > /dev/null; echo $? > /tmp/rc) &
for _ in $(seq 40); do sleep 0.25; pgrep -x icewm > /dev/null && break; done; sleep 1.5
ok "IceWM runs" "$(pgrep -cx icewm)" 1
like "as the window manager" "$(DISPLAY=:0 xprop -root _NET_SUPPORTING_WM_CHECK 2>&1)" "window id"
like "Debian's own start of a session" "$(setpriv --reuid ann --regid ann --clear-groups cat "/proc/$(pgrep -x icewm)/environ" | tr '\0' '\n')" "XDG_SESSION_TYPE=x11"
$A back; wait; ok "and back" "$(cat /tmp/rc) $(pgrep -c 'icewm|Xvfb')" "0 0"
# the login screen
ok "none" "$($S screen)" ""
mkdir -p /usr/lib/systemd/system /etc/systemd/system; echo "[Service]" > /usr/lib/systemd/system/gdm3.service; ln -s /usr/lib/systemd/system/gdm3.service /etc/systemd/system/display-manager.service
ok "there is one" "$($S screen)" "on gdm3"
$A screen off 2> /dev/null; ok "not for everybody" "$? $($S screen)" "1 on gdm3"
$S screen off; ok "off" "$? $($S screen)" "0 off gdm3"
$S screen on; ok "on again" "$? $($S screen) $(readlink /etc/systemd/system/display-manager.service)" "0 on gdm3 /usr/lib/systemd/system/gdm3.service"
# with an X server or without (what the noX edition is)
mkdir -p /etc/kilobyte; [ -e /usr/bin/Xorg ] || ln -s /bin/true /usr/bin/Xorg
ok "with X at first" "$($S x)" on
$A x off 2> /dev/null; ok "not for everybody" "$? $($S x)" "1 on"
$S x off; ok "without X" "$? $($S x) $(ls /etc/kilobyte/nox) $(ls /usr/share/xsessions | grep megabyte)" "0 off /etc/kilobyte/nox megabyte.desktop.off"
$S x off; ok "twice is no mistake" "$? $($S x)" "0 off"
like "the others are still there" "$($A list)" "x11:icewm"
$S x on; ok "with X again" "$? $($S x) $(ls /usr/share/xsessions | grep megabyte)" "0 on megabyte.desktop"
mv /usr/bin/Xorg /tmp/; $S x off; $S x on 2> /dev/null; ok "no X server, no X" "$? $($S x)" "1 off"; mv /tmp/Xorg /usr/bin/
[ $bad = 0 ] && echo "All right."
exit $bad
