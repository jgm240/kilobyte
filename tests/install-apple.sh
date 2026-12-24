#!/bin/bash
# The whole of Setup, on a pretended Mac: it runs from the image as it would
# from the stick, with its questions answered by a small program, and installs
# on a disk that looks like a Mac's. (On a 64-bit ARM Linux, as root.)
#
#   tests/install-apple.sh megabyte-1.5-arm64-apple.iso DIRECTORY
#
# DIRECTORY/disk can then be started with tools/boot-pictures.sh (arm-disk).
set -u
iso=$(realpath "$1"); mkdir -p "$2"; T=$(realpath "$2"); fails=0
cd "$(dirname "$0")/.."
. tests/pretend-mac.sh
ok() { if eval "$2"; then echo "ok    $1"; else echo "FAIL  $1   ($2)"; fails=$((fails + 1)); fi; }
export APPLE_DT=$T/dt
mkdir -p "$T"/{dt/chosen,iso,squash,up,work,sys,esp,root}
mac
[ -b "${L}p4" ] || { echo "FAIL  no pretended disk could be made"; exit 1; }
mount "${L}p4" "$T/esp"; mkdir -p "$T/esp/m1n1" "$T/esp/asahi"
head -c 300000 /dev/urandom > "$T/esp/m1n1/boot.bin"; echo "from the Mac" > "$T/esp/asahi/keep"
umount "$T/esp"

mount -o loop,ro "$iso" "$T/iso"
mount -o loop,ro "$T/iso/live/filesystem.squashfs" "$T/squash"
mount -t overlay -o "lowerdir=$T/squash,upperdir=$T/up,workdir=$T/work" overlay "$T/sys"
S=$T/sys
for d in dev proc sys; do mount --rbind /$d "$S/$d"; mount --make-rslave "$S/$d"; done
mount -t tmpfs run "$S/run"; mkdir -p "$S/run/live/rootfs/filesystem.squashfs" "$S/pretend"
mount --bind "$T/squash" "$S/run/live/rootfs/filesystem.squashfs"
cp -r "$T/dt" "$S/pretend/"
head -c 9 /dev/urandom | base64 > "$S/pretend/word"
cat > "$S/usr/local/bin/dialog" <<'D'
#!/bin/bash
# Answers Setup's questions (dialog gives its answer on the error output).
all="$*"
case $all in
*--gauge*)      cat > /pretend/progress; exit 0 ;;
*--textbox*)    for a; do [ -f "$a" ] && tail -n 60 "$a" > /pretend/failed; done; exit 0 ;;
*--passwordbox* | *--insecure*) printf %s "$(cat /pretend/word)" >&2 ;;
*" Keyboard "*) printf us >&2 ;;
*" Time Zone "*) printf UTC >&2 ;;
*"Computer Name"*) printf macbook >&2 ;;
*--inputbox*)   printf ada >&2 ;;
*" Where to install "*) for a; do [[ $a =~ ^[0-9]+:[0-9]+$ ]] && { printf %s "$a" >&2; break; }; done ;;
*"is Installed"*) exit 1 ;;                       # restart: later
*--msgbox*)     printf '%s\n' "$all" >> /pretend/messages ;;
esac
exit 0
D
chmod 755 "$S/usr/local/bin/dialog"
# FROM_HERE=1: Setup as it is in this folder, not as in the image.
[ -z "${FROM_HERE:-}" ] || for f in usr/sbin/kilobyte-install usr/lib/kilobyte/{lib,setup-apple,setup-questions}.sh; do cp "rootfs/$f" "$S/$f"; done

F=5896192 N=8521728           # the free space, as tests/setup-apple.sh finds it
ESP="5768006 128000"          # (the boot part gets files: it is looked at as files)
sync; before=$(sums $ESP $F $N)
table=$(sfdisk --dump "$L")
chroot "$S" env -i PATH=/usr/local/bin:/usr/sbin:/usr/bin:/sbin:/bin HOME=/root TERM=linux APPLE_DT=/pretend/dt \
    /usr/sbin/kilobyte-install; echo "(Setup ended with $?)"
cat "$S/pretend/messages" "$S/pretend/failed" 2>/dev/null
cp "$S/var/log/kilobyte-install.log" "$T/" 2>/dev/null
ok "Setup says that it is done" '[ "$(cat "$S/run/kilobyte-install.status")" = ok ]'
[ ! -s "$S/pretend/progress" ] || grep -A2 XXX "$S/pretend/progress" | grep '^  ' | uniq | tail -n 4
for d in run proc sys dev; do umount -R -l "$S/$d"; done
umount -l "$S" "$T/squash" "$T/iso"; sync
ok "not one byte of the others is different" '[ "$(sums $ESP $F $N)" = "$before" ]'
ok "the other partitions are in the table as before" '[ "$(sfdisk --dump "$L" | grep -v "name=\"megabyte\"")" = "$table" ]'
mount -o ro "${L}p4" "$T/esp"; mount -o ro "${L}p6" "$T/root"
find "$T/esp" -type f | sed "s|$T/esp/|  boot part: |"
ok "the boot part has a boot loader" '[ -s "$T/esp/EFI/BOOT/BOOTAA64.EFI" ]'
ok "and still what was there" 'grep -qx "from the Mac" "$T/esp/asahi/keep" && [ -s "$T/esp/m1n1/boot.bin" ]'
ok "the system is there" '[ -s "$T/root/boot/grub/grub.cfg" ] && ls "$T"/root/boot/vmlinuz-*asahi* > /dev/null && [ -d "$T/root/home/ada" ]'
ok "without the live user" '[ -s "$T/root/etc/passwd" ] && ! grep -q "^user:" "$T/root/etc/passwd"'
ok "the kernel starts from the right partition" 'grep -q "root=UUID=$(blkid -s UUID -o value "${L}p6")" "$T/root/boot/grub/grub.cfg"'
ok "both are in fstab" 'grep -q "$(blkid -s UUID -o value "${L}p4").*/boot/efi" "$T/root/etc/fstab" && grep -q "$(blkid -s UUID -o value "${L}p6")" "$T/root/etc/fstab"'
umount "$T/esp" "$T/root"
losetup -d "$L"
rm -rf "$T/up" "$T/work"
echo "$fails failed"; [ $fails = 0 ]
