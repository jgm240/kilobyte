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
ok "a 100 MB exFAT drive is made"     'root_create "$disk" "$first" 204800 exfat Shared >/dev/null; blkid -p -s TYPE -o value "$(p 2)" | grep -q exfat'
ok "nothing else changed"             '[ "$(table "$disk" | grep -c .)" = 2 ]'

echo "== a fresh file system, and a new name"
ok "format the first as ext4"         'root_format "$(p 1)" ext4 Work >/dev/null; blkid -s TYPE -o value "$(p 1)" | grep -q ext'
ok "its name is Work"                 'blkid -s LABEL -o value "$(p 1)" | grep -q Work'
ok "rename it to Jobs"                'root_label "$(p 1)" Jobs >/dev/null; blkid -s LABEL -o value "$(p 1)" | grep -q Jobs'

echo "== turning a partition back into free space"
ok "erase the exFAT one"              'root_erase "$(p 2)" >/dev/null; [ "$(table "$disk" | grep -c .)" = 1 ]'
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
no "formatting the macOS partition is refused" 'root_format "$(p 1)" ext4 X 2>/dev/null'
no "erasing the macOS partition is refused"    'root_erase "$(p 1)" 2>/dev/null'
# a partition Megabyte itself made (name megabyte) may be changed
sfdisk --delete "$disk" 2 >/dev/null 2>&1
first=$(free_gaps "$disk" 2048 | head -n1 | cut -d" " -f1)
ok "a new drive made on a Mac is named megabyte" 'root_create "$disk" "$first" 102400 exfat Share >/dev/null; blkid -p -s PART_ENTRY_NAME -o value "$(p 2)" | grep -qx megabyte'
ok "and it is not protected"               '! protected "$(p 2)" >/dev/null'
ok "the macOS container is still there, untouched" 'blkid -p -s PART_ENTRY_TYPE -o value "$(p 1)" | grep -qi 7c3457ef'
rm -f /etc/kilobyte/apple

[ $bad = 0 ] && echo "ALL OK"
exit $bad
