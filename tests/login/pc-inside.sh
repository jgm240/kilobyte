#!/bin/bash
# (in the emulated computer, as root, started by tests/login/pc.sh) The live
# system becomes one with this tree's login, where nobody is logged in by
# itself; then it says on the serial line who has the screen.
exec > /dev/ttyS0 2>&1
cd "$(dirname "$0")" || exit 1
tar -C / -xf lib.tar && install -m 755 megabyte /usr/bin/megabyte
. /usr/lib/kilobyte/setup-questions.sh
useradd -m -c "Ada Lovelace" -s /bin/bash -G "$(user_groups /etc/group)" ann
echo "ann:$(cat word)" | chpasswd; rm word
rm /etc/systemd/system/getty@tty1.service.d/autologin.conf
/usr/lib/kilobyte/boot-style config
# As when the computer starts: the animation, the end of the messages, the login.
systemctl stop getty@tty1; loginctl terminate-user user; sleep 2; rm -rf /run/megabyte-splash
systemctl restart --no-block megabyte-splash; sleep 3; echo "SPLASH $(pgrep -fc 'megabyte --splash')"
systemctl restart kilobyte-post; systemctl start getty@tty1
for n in $(seq 400); do
    if pgrep -f '^/usr/bin/megabyte --login' > /dev/null; then s=asks
    elif pgrep -u ann -x megabyte > /dev/null; then s=ann
    elif pgrep -f 'agetty.*--noclear tty1' > /dev/null || pgrep -t tty1 -x login > /dev/null; then s=text
    else s=nothing; fi
    echo "STATE $n $s $(loginctl list-sessions --no-legend | awk '{ print $3 }' | sort -u | tr '\n' ' ')$(cat /var/lib/kilobyte/last-login 2>/dev/null | sed 's/^/last:/')"
    sleep 1
done
