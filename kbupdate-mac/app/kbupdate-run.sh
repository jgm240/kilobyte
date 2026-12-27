#!/bin/bash
# kbupdate-mac's helper, run as root (the app asks macOS for the password):
# finds Megabyte's partition, takes the kernel and the first drivers from it,
# and starts the little machine that updates it.
#
#   kbupdate-run.sh check|update LOG STOP
#
# LOG gets everything the machine says (the app reads it); if the file STOP
# appears before the step "Installing", the machine is stopped. Only two
# partitions are given to the machine: Megabyte's own, and its boot partition
# (read only). Nothing else on the disk is touched.
set -u
MODE=$1 LOG=$2 STOP=$3
HERE=$(cd "$(dirname "$0")" && pwd)
DF=""
for d in /opt/homebrew/opt/e2fsprogs/sbin/debugfs /usr/local/opt/e2fsprogs/sbin/debugfs /opt/homebrew/sbin/debugfs; do
    [ -x "$d" ] && { DF=$d; break; }
done
say() { echo "KBVM $*" >> "$LOG"; }
fail() { say "error $*"; say "exit 1"; exit 1; }
case $MODE in check | update) ;; *) fail "unknown mode $MODE" ;; esac
[ "$(id -u)" = 0 ] || fail "This needs administrator rights."
[ -n "$DF" ] || fail "debugfs is missing. Install it in Terminal: brew install e2fsprogs"

say "step 0 Looking for Megabyte on this Mac"
# --- Megabyte's partition: a Linux partition on an internal disk, named "megabyte"
found=()
while read -r dev; do
    [ -n "$dev" ] || continue
    "$DF" -R stats "/dev/$dev" 2>/dev/null | grep -q '^Filesystem volume name: *megabyte$' && found+=("$dev")
done < <(diskutil list -plist internal | plutil -convert json -o - - | python3 -c '
import json, sys
d = json.load(sys.stdin)
for disk in d.get("AllDisksAndPartitions", []):
    for p in disk.get("Partitions", []):
        if p.get("Content") in ("Linux Filesystem", "0FC63DAF-8483-4772-8E79-3D69D8477DE4"):
            print(p["DeviceIdentifier"])')
[ ${#found[@]} -eq 1 ] || fail "Megabyte's partition was not found exactly once (found: ${found[*]:-none})."
DISK=/dev/${found[0]}
if diskutil info "$DISK" | grep -q 'Mounted: *Yes'; then fail "$DISK is in use by macOS."; fi
size=$(diskutil info "$DISK" | sed -n 's/.*Disk Size: *\([^(]*\).*/\1/p' | head -n 1)
say "found $DISK ${size% }"

W=$(mktemp -d /tmp/kbupdate-mac.XXXXXX)
trap 'rm -rf "$W"' EXIT
get() { "$DF" -R "dump \"$1\" \"$2\"" "$DISK" >/dev/null 2>&1 && [ -s "$2" ]; }
link() { "$DF" -R "stat \"$1\"" "$DISK" 2>/dev/null | sed -n 's/^Fast link dest: "\(.*\)"$/\1/p'; }

# --- the boot partition, as Megabyte's own fstab names it (by PARTUUID)
get /etc/fstab "$W/fstab" || fail "Megabyte's /etc/fstab cannot be read."
part=$(awk '$2 == "/boot/efi" { print $1 }' "$W/fstab" | sed -n 's/^PARTUUID=//p' | tr 'a-z' 'A-Z')
ESP=""
if [ -n "$part" ]; then
    while read -r dev; do
        [ "$(diskutil info "$dev" 2>/dev/null | sed -n 's/.*Disk \/ Partition UUID: *//p' | tr 'a-z' 'A-Z')" = "$part" ] && { ESP=/dev/$dev; break; }
    done < <(diskutil list internal | awk '/disk[0-9]+s[0-9]+$/ { print $NF }')
fi
[ -n "$ESP" ] || fail "Megabyte's boot partition was not found."
remount=""
if diskutil info "$ESP" | grep -q 'Mounted: *Yes'; then
    diskutil unmount "$ESP" >/dev/null 2>&1 || fail "Megabyte's boot partition is in use by macOS: close what uses it."
    remount=1
fi

# --- the kernel Megabyte starts with, and the drivers for disk and boot partition
kernel=$(link /vmlinuz); kernel=${kernel#/}
if [ -z "$kernel" ]; then
    kernel=boot/$("$DF" -R "ls -p /boot" "$DISK" 2>/dev/null | awk -F/ '$6 ~ /^vmlinuz-/ { print $6 }' | sort -V | tail -n 1)
fi
ver=${kernel##*vmlinuz-}
get "/$kernel" "$W/vmlinuz" || fail "Megabyte's kernel ($kernel) cannot be read."
get "/lib/modules/$ver/modules.dep" "$W/modules.dep" || fail "The drivers of kernel $ver cannot be read."
"$DF" -R "dump /lib/modules/$ver/modules.builtin $W/modules.builtin" "$DISK" >/dev/null 2>&1
mkdir -p "$W/rd/modules"
: > "$W/rd/modules/order"
want() { # want NAME: it and what it needs, in the order they load
    local m=$1 path deps d
    grep -q "/$m\.ko" "$W/modules.builtin" 2>/dev/null && return 0
    path=$(grep -E "(^|/)$m\.ko(\.[a-z]+)?:" "$W/modules.dep" | head -n 1 | cut -d: -f1)
    [ -n "$path" ] || fail "The driver $m is missing from kernel $ver."
    grep -qx "$(basename "$path")" "$W/rd/modules/order" && return 0
    for d in $(grep -E "^$path:" "$W/modules.dep" | cut -d: -f2); do want "$(basename "$d" | sed 's/\.ko.*$//')"; done
    get "/lib/modules/$ver/$path" "$W/rd/modules/$(basename "$path")" || fail "The driver $m cannot be read."
    basename "$path" >> "$W/rd/modules/order"
}
for m in virtio_blk ext4 nls_cp437 nls_ascii vfat; do want "$m"; done
say "kernel $ver, $(wc -l < "$W/rd/modules/order" | tr -d ' ') drivers"

cp "$HERE/kbvm-init" "$W/rd/init" && cp "$HERE/kbvm.sh" "$W/rd/kbvm.sh" && chmod 755 "$W/rd/init" "$W/rd/kbvm.sh" || fail "The app is incomplete."
(cd "$W/rd" && find . | cpio -o -H newc 2>/dev/null | gzip -9 > "$W/initrd.gz") || fail "The start-up files could not be made."

# --- the machine
say "step 0 Starting the little machine"
cmd="console=hvc0 loglevel=3 kbvm.mode=$MODE kbvm.esp=1"
ro=""; [ "$MODE" = check ] && { cmd="$cmd kbvm.ro=1"; ro=--readonly; }
"$HERE/kbupdate-vm" "$W/vmlinuz" "$W/initrd.gz" "$cmd" "$DISK" $ro --esp "$ESP" >> "$LOG" 2>&1 &
vm=$!
while kill -0 "$vm" 2>/dev/null; do
    if [ -e "$STOP" ]; then
        # (only before anything is written: the steps up to 4 are in memory)
        if grep -q '^KBVM step [5-6] ' "$LOG"; then
            say "note It is installing now and cannot be stopped; it will finish soon."
            rm -f "$STOP"
        else
            kill "$vm" 2>/dev/null; wait "$vm" 2>/dev/null
            say "stopped Nothing was changed."
            say "exit 2"
            break
        fi
    fi
    sleep 1
done
wait "$vm" 2>/dev/null
[ -z "$remount" ] || diskutil mount "$ESP" >/dev/null 2>&1 || true
grep -q '^KBVM exit ' "$LOG" || say "exit 3"
exit 0
