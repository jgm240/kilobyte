#!/bin/bash
# The partition manager (apps/disks) on a pretend disk: a file set up as a GPT
# disk with losetup. It makes partitions in free space, formats and erases
# them, and — pretending to be a Mac — refuses to touch Apple's partitions.
# Needs root and loop devices (a privileged container). It changes no real disk.
set -u
here=$(cd "$(dirname "$0")/../.." && pwd)
bad=0
ok() { if eval "$2"; then echo "ok      $1"; else bad=1; echo "WRONG   $1  [$2]"; fi; }
no() { if eval "$2"; then bad=1; echo "WRONG   $1 (should have refused)"; else echo "ok      $1"; fi; }

img=$(mktemp); truncate -s 400M "$img"
disk=$(losetup --find --show -P "$img") || { echo "no loop device (run privileged)"; exit 1; }
trap 'losetup -d "$disk" 2>/dev/null; rm -f "$img"' EXIT
# one partition at the front, the rest free
sfdisk "$disk" >/dev/null 2>&1 <<PART
label: gpt
start=2048, size=102400, type=0fc63daf-8483-4772-8e79-3d69d8477de4, name=one
PART
partx -u "$disk" >/dev/null 2>&1; sleep 1
export KB_DISKS_TEST=1
. "$here/rootfs/usr/lib/kilobyte/apps/disks"
p() { echo "${disk}p$1"; }

echo "== reading the disk"
ok "it sees the partition"            'table "$disk" | grep -q "^1 2048 102400"'
ok "it finds the free space after it" 'free_gaps "$disk" 2048 | grep -q "^104448 "'

echo "== making a partition in free space (exFAT, like a shared drive)"
first=$(free_gaps "$disk" 2048 | head -n1 | cut -d" " -f1)
all=$(free_gaps "$disk" 2048 | head -n1 | cut -d" " -f2)
ok "a 100 MB exFAT drive is made"     '(root_create "$disk" "$first" 204800 exfat Shared >/dev/null); blkid -p -s TYPE -o value "$(p 2)" | grep -q exfat'
ok "nothing else changed"             '[ "$(table "$disk" | grep -c .)" = 2 ]'

echo "== a fresh file system, and a new name"
ok "format the first as ext4"         '(root_format "$(p 1)" ext4 Work >/dev/null); blkid -s TYPE -o value "$(p 1)" | grep -q ext'
ok "its name is Work"                 'blkid -s LABEL -o value "$(p 1)" | grep -q Work'
ok "rename it to Jobs"                '(root_label "$(p 1)" Jobs >/dev/null); blkid -s LABEL -o value "$(p 1)" | grep -q Jobs'

echo "== turning a partition back into free space"
ok "erase the exFAT one"              '(root_erase "$(p 2)" >/dev/null); [ "$(table "$disk" | grep -c .)" = 1 ]'
ok "its space is free again"          'free_gaps "$disk" 2048 | grep -q "^104448 "'

echo "== on a Mac, Apple's partitions are protected"
mkdir -p /etc/kilobyte; touch /etc/kilobyte/apple
# a partition that looks like macOS (Apple APFS type)
sfdisk --delete "$disk" 1 >/dev/null 2>&1
sfdisk "$disk" >/dev/null 2>&1 <<PART
label: gpt
start=2048, size=102400, type=7c3457ef-0000-11aa-aa11-00306543ecac, name=Container
start=104448, size=102400, type=0fc63daf-8483-4772-8e79-3d69d8477de4, name=other
PART
partx -u "$disk" >/dev/null 2>&1; sleep 1
ok "the macOS partition is protected"     'protected "$(p 1)" | grep -qi macos'
ok "a non-Megabyte Linux one is protected too" 'protected "$(p 2)" >/dev/null'
no "formatting the macOS partition is refused" '(root_format "$(p 1)" ext4 X 2>/dev/null)'
no "erasing the macOS partition is refused"    '(root_erase "$(p 1)" 2>/dev/null)'
# a partition Megabyte itself made (name megabyte) may be changed
sfdisk --delete "$disk" 2 >/dev/null 2>&1
first=$(free_gaps "$disk" 2048 | head -n1 | cut -d" " -f1)
ok "a new drive made on a Mac is named megabyte" '(root_create "$disk" "$first" 102400 exfat Share >/dev/null); blkid -p -s PART_ENTRY_NAME -o value "$(p 2)" | grep -qx megabyte'
ok "and it is not protected"               '! protected "$(p 2)" >/dev/null'
ok "the macOS container is still there, untouched" 'blkid -p -s PART_ENTRY_TYPE -o value "$(p 1)" | grep -qi 7c3457ef'
rm -f /etc/kilobyte/apple

echo "== whole disks: copy, write an image, save, one empty drive"
img2=$(mktemp); truncate -s 480M "$img2"
disk2=$(losetup --find --show -P "$img2") || { echo "no second loop device"; exit 1; }
trap 'losetup -d "$disk" "$disk2" 2>/dev/null; rm -f "$img" "$img2" "$t"/*; rmdir "$t" 2>/dev/null' EXIT
t=$(mktemp -d)
# (past the partition table: its second copy is moved to the larger disk's end, which its header says)
ok "a disk is copied onto a larger one"   '(root_clone "$disk" "$disk2") >/dev/null 2>&1 && cmp -s -i 1048576 -n $((398 * 1048576)) "$disk" "$disk2"'
# (the copy has the pretend Mac's partition, too: the second disk is cleared for what follows)
wipefs -aq "$disk2"
no "nor onto a smaller one"               '(root_clone "$disk2" "$disk") >/dev/null 2>&1'
no "nor onto itself"                      '(root_clone "$disk" "$disk") >/dev/null 2>&1'
head -c 20000000 /dev/urandom > "$t/stick.img"
ok "an image is written, and checked"     '(root_flash "$t/stick.img" "$disk2") 2>&1 >/dev/null | grep -q "every byte" && cmp -s -n 20000000 "$t/stick.img" "$disk2"'
xz -T0 -1 -k "$t/stick.img" && rm "$t/stick.img"
ok "a packed one, too"                    '(root_flash "$t/stick.img.xz" "$disk2") >/dev/null 2>&1 && xz -dc "$t/stick.img.xz" | cmp -s -n 20000000 - "$disk2"'
ok "a disk is saved as a packed image"    '(root_save "$disk2" "$t/saved.img.gz") >/dev/null 2>&1 && [ "$(gzip -dc "$t/saved.img.gz" | wc -c)" = $((480 * 1048576)) ]'
ok "a disk becomes one empty drive"       '(root_empty "$disk2" exfat Stick) >/dev/null 2>&1; [ "$(sfdisk -l "$disk2" 2>/dev/null | grep -c "^$disk2")" = 1 ]'
# a pretend Mac disk: macOS is on it, so it is never overwritten
sfdisk "$disk2" >/dev/null 2>&1 <<PART
label: gpt
start=2048, size=102400, type=7c3457ef-0000-11aa-aa11-00306543ecac, name=Container
PART
partx -u "$disk2" >/dev/null 2>&1; sleep 1
no "a disk with macOS is never written"   '(root_flash "$t/stick.img.xz" "$disk2") >/dev/null 2>&1'
ok "and says why"                         'disk_protected "$disk2" | grep -q macOS'
ok "the partition with macOS is untouched" 'sfdisk -d "$disk2" | grep -qi "type=7c3457ef"'

[ $bad = 0 ] && echo "ALL OK"
exit $bad
