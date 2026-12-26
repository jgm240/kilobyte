#!/bin/bash
# (in a container, as root: tests/login/run.sh) kb-login, which decides who
# gets in and how: with a made-up login screen and agetty.
set -u
bad=0
ok() { if [ "$2" = "$3" ]; then echo "ok    $1"; else echo "WRONG $1: \"$2\", not \"$3\""; bad=1; fi; }
L=/usr/lib/kilobyte
mkdir -p $L /etc/kilobyte /etc/default /etc/systemd/system/getty@tty1.service.d
cp /src/rootfs$L/kb-login /src/rootfs$L/boot-style $L/
sed -i 's|/proc/cmdline|/tmp/cmdline|' $L/kb-login; echo quiet > /tmp/cmdline
echo megabyte > /etc/kilobyte/variant
useradd -m ann
printf '#!/bin/sh\necho "agetty $*"\n' > /sbin/agetty; chmod 755 /sbin/agetty
screen() { printf '#!/bin/sh\n[ "$1" = --login ] || exit 0\n%s\n' "$1" > /usr/bin/megabyte; chmod 755 /usr/bin/megabyte; }
text="agetty --noclear tty1 linux"
run() { $L/kb-login tty1 linux 2>&1 | tail -n 1; }
screen 'echo ann > "$2"'
ok "who is right gets in" "$(run)" "agetty --autologin ann --noclear tty1 linux"
ok "and is remembered" "$(cat /var/lib/kilobyte/last-login)" ann
screen 'echo ann > "$2"; exit 3'; ok "it cannot run: text" "$(run)" "$text"
screen 'echo ann > "$2"; exit 1'; ok "a mistake: text, and nobody is let in" "$(run)" "$text"
screen 'echo ann > "$2"; kill -9 $$'; ok "it crashes: the same" "$(run)" "$text"
screen 'exit 5'; ok "text was asked for" "$(run)" "$text"
screen 'exit 0'; ok "no name: nobody gets in" "$(run)" "$text"
for n in nosuch "-f root" "ann --x" "../ann" "ann:x"; do
    screen "echo '$n' > \"\$2\""; ok "not a name: $n" "$(run)" "$text"
done
screen 'echo ann > "$2"'
$L/kb-login screen; ok "it says that it comes" $? 0
for w in kilobyte.login=text single kilobyte.speech=1; do
    echo "quiet $w" > /tmp/cmdline; ok "text with $w" "$(run)" "$text"
done
echo quiet > /tmp/cmdline
: > /etc/kilobyte/speech-on; ok "text when it is read aloud" "$(run)" "$text"
$L/kb-login screen; ok "and it says so" $? 1; rm /etc/kilobyte/speech-on
rm /etc/kilobyte/variant; ok "Kilobyte keeps its own" "$(run)" "$text"; echo megabyte > /etc/kilobyte/variant
mv /usr/bin/megabyte /tmp/; ok "no desktop: text" "$(run)" "$text"; mv /tmp/megabyte /usr/bin/
ok "nothing is left in /run" "$(ls -d /run/kb-login.* 2>/dev/null)" ""
# what systemd starts
$L/boot-style config; ok "not a mistake" $? 0
f=/etc/systemd/system/getty@tty1.service.d/10-megabyte.conf
line=$(sed -n 's/^ExecStart=-//p' $f | sed 's/%I/tty1/; s/\$TERM/linux/; s/\$\$/$/g')
ok "it starts kb-login" "$(eval "$line" 2>&1 | tail -n 1)" "agetty --autologin ann --noclear tty1 linux"
chmod 644 $L/kb-login; ok "without it: text" "$(eval "$line" 2>&1 | tail -n 1)" "$text"; chmod 755 $L/kb-login
cp /lib/systemd/system/getty@.service /etc/systemd/system/ 2>/dev/null
ok "systemd understands it" "$(systemd-analyze verify getty@tty1.service 2>&1 | grep -i "megabyte.conf")" ""
[ $bad = 0 ] && echo "All right."
exit $bad
