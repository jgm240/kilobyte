#!/bin/bash
# Megabyte's ZIP for the installer in macOS, on a pretended Mac, as root on a
# 64-bit ARM Linux with an emulator:
#
#   tests/apple-image.sh megabyte-1.5-arm64-apple.zip INSTALLER DIRECTORY PICTURES
#
# INSTALLER is a copy of https://github.com/jgm240/megabyte-mac-installer: its
# own code installs. Then the disk is started twice in the emulator, and looked
# at in between: did the first start do what it should, and nothing else?
set -u
zip=$(realpath "$1") src=$(realpath "$2"); mkdir -p "$3" "$4"; T=$(realpath "$3") pics=$(realpath "$4") fails=0
cd "$(dirname "$0")/.."
. tests/pretend-mac.sh
ok() { if eval "$2"; then echo "ok    $1"; else echo "FAIL  $1   ($2)"; fails=$((fails + 1)); fi; }
mkdir -p "$T"/{dt/chosen,esp,root,inst}
FIRST=5768192 GB=16                       # (free between the Mac's partitions: about 33 GB)
truncate -s 60G "$T/disk"
sfdisk -q --sector-size 4096 "$T/disk" <<EOF
label: gpt
unit: sectors
first-lba: 6
start=6, size=128000, type=$IBOOT, name="iBootSystemContainer"
start=128006, size=5000000, type=$APFS, name="Container"
start=5128006, size=640000, type=$APFS
start=14417920, size=1310700, type=$REC, name="RecoveryOSContainer"
EOF
for at in 6 127942 128006 5127942 5128006 5767942 14417920 15728556; do
    dd if=/dev/urandom of="$T/disk" bs=4096 seek=$at count=64 conv=notrunc status=none
done
L=$(losetup -b 4096 -P -f --show "$T/disk") || { echo "FAIL  no pretended disk"; exit 1; }
SIZE=$((GB * 1024 * 1024 * 1024)) N=$((GB * 1024 * 256))
before=$(sums $FIRST $N) table=$(sfdisk --dump "$L" | grep '^/dev')
python3 -I tests/apple-image.py "$src" "$zip" "${zip%.zip}-installer_data.json" "$L" $FIRST $SIZE "$T/inst" 2>&1 | tr '\r' '\n' | grep -v '%' | tail -n 14
[ "${PIPESTATUS[0]}" = 0 ] || { echo "FAIL  the installer did not get to its end"; losetup -d "$L"; exit 1; }
E=$(sfdisk --dump "$L" | sed -n 's/^\(\S*p[0-9]*\) : .*type=C12A7328.*/\1/p') R=$(sfdisk --dump "$L" | sed -n 's/^\(\S*p[0-9]*\) : .*type=0FC63DAF.*/\1/p')
ok "two partitions came" '[ -b "$E" ] && [ -b "$R" ] && [ "$(sfdisk --dump "$L" | grep -c ^/dev)" = 6 ]'
ok "the Mac's own are as they were" '[ "$(sums $FIRST $N)" = "$before" ] && [ "$(sfdisk --dump "$L" | grep "^/dev" | grep -vE "0FC63DAF|C12A7328")" = "$table" ]'
first_id=$(blkid -p -s UUID -o value "$R") size=$(blockdev --getsize64 "$R")
mount -o ro "$E" "$T/esp"; find "$T/esp" -type f | sed "s|$T/esp/|      boot part: |"
ok "the boot part is complete" '[ "$(stat -c %s "$T/esp/m1n1/boot.bin")" -gt 1000000 ] && [ -s "$T/esp/EFI/BOOT/BOOTAA64.EFI" ] && [ -e "$T/esp/vendorfw/firmware.cpio" ]'
umount "$T/esp"
mount "$R" "$T/root"
ok "the system is there" '[ -s "$T/root/etc/passwd" ] && [ -s "$T/root/boot/grub/grub.cfg" ] && ls "$T"/root/boot/vmlinuz-*asahi* > /dev/null'
# (so that the emulator's serial port tells how far it gets)
sed -i 's/^\( *linux .*\)/\1 console=ttyAMA0 systemd.show_status=1/' "$T/root/boot/grub/grub.cfg"
sed -i 's/^GRUB_CMDLINE_LINUX="\(.*\)"/GRUB_CMDLINE_LINUX="\1 console=ttyAMA0 systemd.show_status=1"/' "$T/root/etc/default/grub"
ok "nobody has an account yet" '! grep -qE ":[0-9]*:1[0-9]{3}:" "$T/root/etc/passwd"'
ok "no key and no number is in the image that all would share" '[ ! -s "$T/root/etc/machine-id" ] && ! ls "$T"/root/etc/ssh/ssh_host_* 2> /dev/null'
umount "$T/root"; sync; losetup -d "$L"
[ $fails = 0 ] || { echo "$fails failed: it is not started"; exit 1; }
table=$(sfdisk --dump "$T/disk")

echo "--- first start"; KB_KEEP=1 KB_TIMES="60 120 200 260" KB_NAME=mac-first tools/boot-pictures.sh "$T/disk" "$pics" arm-disk > /dev/null
told() { tr -d '\r' < "$pics/$1-serial.txt" | sed 's/\x1b\[[0-9;?]*[a-zA-Z]//g' | grep -a "$2"; }
ok "it starts" 'told mac-first "Linux version" > /dev/null && told mac-first "Reached target.*basic.target" > /dev/null'
ok "still nothing else changed on the disk" '[ "$(sums $FIRST $N)" = "$before" ] && [ "$(sfdisk --dump "$T/disk")" = "$table" ]'
L=$(losetup -b 4096 -P -f --show "$T/disk")
E=$(sfdisk --dump "$L" | sed -n 's/^\(\S*p[0-9]*\) : .*type=C12A7328.*/\1/p') R=$(sfdisk --dump "$L" | sed -n 's/^\(\S*p[0-9]*\) : .*type=0FC63DAF.*/\1/p')
e2fsck -fp "$R" > "$T/fsck.txt" 2>&1; ok "the file system is in order" '[ $? -le 1 ]'
id=$(blkid -p -s UUID -o value "$R")
mount -o ro "$R" "$T/root"; mount -o ro "$E" "$T/esp"
cat "$T/root/var/log/mac-first.log"
ok "it has an identity of its own" '[ -n "$id" ] && [ "$id" != "$first_id" ]'
ok "it fills its partition" '[ $(($(stat -f -c "%b * %S" "$T/root"))) -gt $((size * 9 / 10)) ]'
ok "fstab knows both" 'grep -q "^UUID=$id  / " "$T/root/etc/fstab" && grep -q "^PARTUUID=$(blkid -p -s PART_ENTRY_UUID -o value "$E")  /boot/efi" "$T/root/etc/fstab"'
ok "the boot menu is Debian's, and for this one" 'grep -q "root=UUID=$id" "$T/root/boot/grub/grub.cfg" && ! grep -q MB-FIRST "$T/root/boot/grub/grub.cfg"'
ok "it does all that only once" '[ ! -e "$T/root/etc/kilobyte/mac-image" ] && [ "$(blkid -p -s LABEL -o value "$R")" = megabyte ]'
ok "m1n1 and the Mac's firmware are still there" '[ "$(stat -c %s "$T/esp/m1n1/boot.bin")" -gt 1000000 ] && [ -e "$T/esp/vendorfw/firmware.cpio" ]'
umount "$T/esp" "$T/root"; losetup -d "$L"
echo "--- second start, and the questions"; KB_KEEP=1 KB_ANSWERS=ada KB_TIMES="60 120 170" KB_NAME=mac-second tools/boot-pictures.sh "$T/disk" "$pics" arm-disk > /dev/null
L=$(losetup -b 4096 -P -f --show "$T/disk"); R=$(sfdisk --dump "$L" | sed -n 's/^\(\S*p[0-9]*\) : .*type=0FC63DAF.*/\1/p')
e2fsck -fp "$R" > /dev/null 2>&1; ok "the file system is in order" '[ $? -le 1 ]'
mount -o ro "$R" "$T/root"; H=$T/root/home/ada
ok "who answered has an account" 'grep -q "^ada:" "$T/root/etc/passwd" && [ -d "$H" ]'
ok "the questions do not come again" '[ ! -e "$T/root/etc/systemd/system/getty@tty1.service.d/firstboot.conf" ]'
ok "the desktop came, with a Terminal: $(cut -c1-140 "$H/here" 2> /dev/null)" 'grep -q "root=UUID=$id" "$H/here"'
ok "the computer is called megabyte" 'grep -qx megabyte "$T/root/etc/hostname"'
umount "$T/root"; losetup -d "$L"
ok "still nothing else changed on the disk" '[ "$(sums $FIRST $N)" = "$before" ] && [ "$(sfdisk --dump "$T/disk")" = "$table" ]'
echo "$fails failed"; [ $fails = 0 ]
