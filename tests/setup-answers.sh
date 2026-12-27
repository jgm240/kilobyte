#!/bin/bash
# kilobyte-install's --plan and --answers (what Megabyte's Setup, setup.rs,
# uses) on a pretend live system in a container: what can be chosen, and that
# wrong answers are refused before anything is written. No disk is changed.
#   docker run -i --rm -v "$PWD":/w:ro debian:testing bash /w/tests/setup-answers.sh
set -u
apt-get -qq update >/dev/null 2>&1
DEBIAN_FRONTEND=noninteractive apt-get -qq install -y tzdata dialog fdisk >/dev/null 2>&1
bad=0
ok() { if eval "$2"; then echo "ok      $1"; else bad=1; echo "WRONG   $1  [$2]"; fi; }
cp -r /w/rootfs/usr/lib/kilobyte /usr/lib/kilobyte
mkdir -p /run/live/rootfs/filesystem.squashfs/usr /run/live/rootfs/filesystem.squashfs/etc
printf 'root:x:0:0::/root:/bin/bash\nuser:x:1000:1000::/home/user:/bin/bash\nmessagebus:x:100:100::/:/bin/false\n' > /run/live/rootfs/filesystem.squashfs/etc/passwd
printf 'XKBLAYOUT="de"\n' > /etc/default/keyboard 2>/dev/null || { mkdir -p /etc/default; printf 'XKBLAYOUT="de"\n' > /etc/default/keyboard; }
ln -sf /usr/share/zoneinfo/Europe/Vienna /etc/localtime
I=/w/rootfs/usr/sbin/kilobyte-install
plan=$(bash $I --plan)
ok "it says the keyboard and time zone"  'grep -qx "keymap	de" <<<"$plan" && grep -qx "tz	Europe/Vienna" <<<"$plan"'
ok "it lists disks"                      'grep -q "^disk	/dev/" <<<"$plan" || ! lsblk -dn >/dev/null 2>&1'
say() { printf '%s\n' "$@" | bash $I --answers; }
base=(KEYMAP=de TZONE=Europe/Vienna HOST=megabyte NAME=ada PW1=a=b AUTOLOGIN=yes)
ok "a disk that is not there"   'say MODE=disk DISK=/dev/nope "${base[@]}" | grep -q "not a disk"'
ok "a wrong computer name"      'say MODE=disk HOST=-x NAME=ada PW1=a KEYMAP=de TZONE=UTC | grep -q "name: only"'
ok "a name of the system"       'say MODE=disk HOST=mb NAME=messagebus PW1=a KEYMAP=de TZONE=UTC | grep -q reserved'
ok "no password"                'say MODE=disk HOST=mb NAME=ada PW1= KEYMAP=de TZONE=UTC | grep -q "password is empty"'
ok "a time zone that is a path" 'say MODE=disk HOST=mb NAME=ada PW1=a KEYMAP=de TZONE=../../etc/passwd | grep -q "time zone"'
ok "no Mac"                     'say MODE=apple HOST=mb NAME=ada PW1=a KEYMAP=de TZONE=UTC | grep -q "no Mac"'
ok "no Windows"                 'say MODE=alongside KB_SIZE=4000000000 HOST=mb NAME=ada PW1=a KEYMAP=de TZONE=UTC | grep -q "Windows"'
ok "nothing chosen"             'say HOST=mb NAME=ada PW1=a KEYMAP=de TZONE=UTC | grep -q "where to install"'
[ $bad = 0 ] && echo "ALL OK"
exit $bad
