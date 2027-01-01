#!/bin/bash
# kilobyte-install's --plan and --answers (what Megabyte's Setup, setup.rs,
# uses) on a pretend live system in a container: what can be chosen, and that
# wrong answers are refused before anything is written. No disk is changed.
#   docker run -i --rm -v "$PWD":/w:ro debian:testing bash /w/tests/setup-answers.sh
# With --privileged it also makes partitions on a pretend disk (a loop device
# on a file) the way Setup does, and checks what it says about them.
set -u
apt-get -qq update >/dev/null 2>&1
DEBIAN_FRONTEND=noninteractive apt-get -qq install -y tzdata dialog fdisk python3 dosfstools e2fsprogs udev >/dev/null 2>&1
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
ok "a partition that is not there" 'say MODE=part PART=/dev/nope "${base[@]}" | grep -q "not a partition"'

# Partitions, on a pretend disk
if truncate -s 8G /tmp/disk.img && L=$(losetup -fP --show /tmp/disk.img 2>/dev/null); then
    export KB_INSTALL_TEST_DISK=$L
    # (a container's /dev gets no nodes for new partitions by itself)
    while :; do
        for q in /sys/block/${L#/dev/}/${L#/dev/}p*; do
            [ -e "$q/dev" ] || continue
            # (and again when the kernel numbers it anew)
            [ "$(stat -c '%t:%T' "/dev/${q##*/}" 2>/dev/null)" = "$(printf '%x:%x' $(tr : ' ' < "$q/dev"))" ] && continue
            rm -f "/dev/${q##*/}"; mknod "/dev/${q##*/}" b $(tr : ' ' < "$q/dev")
        done
        sleep 0.05
    done 2>/dev/null &
    nodes=$!
    D=/usr/lib/kilobyte/apps/disks
    mkdir -p /run/live/medium
    plan=$(bash $I --plan)
    ok "the pretend disk is offered"       'grep -q "^disk	$L	" <<<"$plan" && grep -qx "table	$L	-" <<<"$plan"'
    ok "a disk without a table gets one"   'bash $D --root table $L | grep -q "empty partition table" && [ "$(blkid -p -s PTTYPE -o value $L)" = gpt ]'
    ok "a table is not made twice"         '! bash $D --root table $L 2>/dev/null'
    read -r _ _ first n _ < <(bash $I --plan | grep "^free	$L	")
    ok "all of it is free"                 '[ "$first" = 2048 ] && [ $((n / 2048)) -gt 8000 ]'
    bash $D --root create $L 2048 1048576 efi EFI >/dev/null 2>&1
    bash $D --root create $L 1050624 2097152 ext4 small >/dev/null 2>&1
    bash $D --root create $L 3147776 $((n - 3147776 + 2048)) ext4 big >/dev/null 2>&1
    partx -u $L 2>/dev/null; udevadm settle 2>/dev/null
    plan=$(bash $I --plan)
    [ -n "${SHOW:-}" ] && { grep "$L" <<<"$plan"; say MODE=part PART=${L}p1 "${base[@]}"; say MODE=part PART=${L}p3 "${base[@]}"; }
    ok "three partitions"                  '[ "$(grep -c "^part	$L	" <<<"$plan")" = 3 ]'
    ok "the first is the boot partition"   'grep -q "^part	$L	${L}p1	1048576	536870912	vfat	EFI	efi	-$" <<<"$plan"'
    ok "the others are for data"           'grep -q "^part	$L	${L}p3	.*	ext4	big	-	-$" <<<"$plan"'
    ok "no free space is left"             '! grep -q "^free	$L	" <<<"$plan"'
    ok "not into the boot partition"       'say MODE=part PART=${L}p1 "${base[@]}" | grep -q "boot partition, not"'
    ok "not into a small one"              'say MODE=part PART=${L}p2 "${base[@]}" | grep -q "smaller than 4 GB"'
    ok "BIOS and GPT: GRUB needs its part" 'say MODE=part PART=${L}p3 "${base[@]}" | grep -q "BIOS boot partition"'
    ok "a partition is deleted"            'bash $D --root erase ${L}p2 | grep -q "free space" && grep -q "^free	$L	1050624	2097152	" <<<"$(bash $I --plan)"'
    kill $nodes
    losetup -d $L
else
    echo "(no partitions: start the container with --privileged to check them)"
fi
[ $bad = 0 ] && echo "ALL OK"
exit $bad
