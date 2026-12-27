# Setup on Macs with Apple's own chips (sourced by kilobyte-install).
#
# How it goes, as the Asahi Linux project asks of other systems
# (https://asahilinux.org/docs/alt/policy/): the owner runs Asahi's own
# installer in macOS and chooses "UEFI environment only". That makes room and
# puts a small boot part (an EFI partition) for one more system on the disk.
# Then this stick starts, and Setup uses the FREE SPACE, and nothing else.
#
# The rules here, without exception:
#   - nothing that is on the disk is changed, moved, formatted or deleted:
#     damaged Apple partitions mean restoring the whole Mac from another one
#   - one new partition is added, in space that belongs to no partition
#   - the boot part is the one this very start came from; files are added to it
#   - before and after, the partition table is compared entry by entry

APPLE_DT=${APPLE_DT:-/proc/device-tree}
APPLE_MIN_GB=${APPLE_MIN_GB:-12}
APPLE_TYPE=B921B045-1DF0-41C3-AF44-4C6F280D3FAE     # Linux root (ARM 64-bit)

is_apple() { tr '\0' '\n' 2>/dev/null < "$APPLE_DT/compatible" | grep -qx 'apple,arm-platform'; }

# The EFI partition this start came from, as the boot loader tells: its PARTUUID.
apple_esp() {
    local id p
    [ -r "$APPLE_DT/chosen/asahi,efi-system-partition" ] || return 1
    id=$(tr -d '\0' < "$APPLE_DT/chosen/asahi,efi-system-partition" | tr A-Z a-z)
    [[ $id =~ ^[0-9a-f-]{36}$ ]] || return 1
    while read -r p; do
        [ "$(blkid -p -s PART_ENTRY_UUID -o value "$p" 2>/dev/null)" = "$id" ] && { echo "$p"; return 0; }
    done < <(lsblk -lnpo PATH,TYPE | awk '$2 == "part" { print $1 }')
    return 1
}

# The partitions of a disk, one a line, in a form that can be compared:
# number, first sector, sectors, type, id, name.
apple_table() {
    sfdisk --json "$1" 2>/dev/null | python3 -c '
import json, re, sys
t = sys.stdin.read()                      # (nothing: no table, or none that can be read)
for p in json.loads(t)["partitiontable"].get("partitions", []) if t.strip() else []:
    print(re.search(r"(\d+)$", p["node"])[1], p["start"], p["size"], p["type"], p["uuid"], p.get("name", ""))'
}

# Room that belongs to no partition, large enough: "FIRST-SECTOR SECTORS" (in
# the disk's sectors, from and to whole mebibytes).
apple_free() {
    local disk=$1 ss
    ss=$(blockdev --getss "$disk") || return 1
    apple_table "$disk" | python3 -c '
import sys
ss, size, least = (int(a) for a in sys.argv[1:])
step = 1048576 // ss
taken = sorted((int(f[1]), int(f[1]) + int(f[2])) for f in (l.split(" ", 5) for l in sys.stdin if l.strip()))
if not taken:
    sys.exit(1)                 # an empty table is not a Mac: better nothing
at = step                       # (the table itself, and its copy at the end)
for a, b in taken + [(size // ss - step, size // ss)]:
    first, last = -(-at // step) * step, a // step * step
    if (last - first) * ss >= least << 30:
        print(first, last - first)
    at = max(at, b)' "$ss" "$(blockdev --getsize64 "$disk")" "$APPLE_MIN_GB"
}

# Add one partition there. Prints its device. Everything else has to be as
# before, or nothing goes on.
apple_add() { # apple_add DISK FIRST SECTORS
    local disk=$1 first=$2 n=$3 before after new dev
    before=$(apple_table "$disk")
    [ -n "$before" ] || { echo "the partition table cannot be read" >&2; return 1; }
    # (once more, now: is that room still free?)
    apple_free "$disk" | grep -qx "$first $n" || { echo "that room is not free any more" >&2; return 1; }
    sfdisk --dump "$disk" > "${APPLE_SAVE:-/var/log}/partitions-before.txt" || return 1
    # first only as a rehearsal
    printf 'start=%s, size=%s, type=%s, name=megabyte\n' "$first" "$n" $APPLE_TYPE |
        sfdisk --append --no-act --no-reread --wipe never --wipe-partitions never "$disk" >&2 || return 1
    printf 'start=%s, size=%s, type=%s, name=megabyte\n' "$first" "$n" $APPLE_TYPE |
        sfdisk --append --no-reread --no-tell-kernel --wipe never --wipe-partitions never "$disk" >&2 || return 1
    after=$(apple_table "$disk")
    new=$(comm -13 <(sort <<< "$before") <(sort <<< "$after"))
    if [ -n "$(comm -23 <(sort <<< "$before") <(sort <<< "$after"))" ] || [ "$(grep -c . <<< "$new")" != 1 ] ||
       [ "$(cut -d ' ' -f 2,3 <<< "$new")" != "$first $n" ] || [ "$(cut -d ' ' -f 4 <<< "$new")" != $APPLE_TYPE ]; then
        echo "the partition table is not what it should be: nothing more is done (it was saved in partitions-before.txt)" >&2
        return 1
    fi
    partx --add --nr "${new%% *}" "$disk" >&2 || partx --update --nr "${new%% *}" "$disk" >&2 || true
    udevadm settle 2>/dev/null || sleep 1
    dev=$(sfdisk --json "$disk" | python3 -c '
import json, sys
print(next(p["node"] for p in json.load(sys.stdin)["partitiontable"]["partitions"] if p["node"].endswith(sys.argv[1]) and p["start"] == int(sys.argv[2])))' "${new%% *}" "$first")
    [ -b "$dev" ] && [ "$(blockdev --getsize64 "$dev")" = $((n * $(blockdev --getss "$disk"))) ] || { echo "the new partition did not appear" >&2; return 1; }
    echo "$dev"
}

# May this be formatted? Only what apple_add just made.
apple_is_ours() { # apple_is_ours DEVICE FIRST SECTORS
    local e
    e=$(blkid -p -s PART_ENTRY_TYPE -s PART_ENTRY_NAME -s PART_ENTRY_OFFSET -o export "$1" 2>/dev/null)
    grep -qix "PART_ENTRY_TYPE=$APPLE_TYPE" <<< "$e" && grep -qx 'PART_ENTRY_NAME=megabyte' <<< "$e" &&
        [ "$(blockdev --getsize64 "$1")" = $(($3 * $(blockdev --getss "$1"))) ]
}

gib() { awk -v b="$1" 'BEGIN { printf "%.0f GB", b / 1000000000 }'; }

# The questions about the disk. Sets DISK, EFI_PART, APPLE_FIRST, APPLE_SECTORS.
# Whether this Mac can take the system (its boot part, nothing there yet):
# sets EFI_PART and DISK, or says why not in APPLE_WHY.
apple_check() {
    local other
    APPLE_WHY=
    if ! EFI_PART=$(apple_esp); then
        APPLE_WHY="This Mac was not started from a boot part made for Megabyte.\n\nIn macOS, run the installer of Asahi Linux and choose \"UEFI environment only\", and leave room for Megabyte. Then start from there, with this stick plugged in."
        return 1
    fi
    DISK=/dev/$(lsblk -no PKNAME "$EFI_PART" | head -n 1)
    [ -b "$DISK" ] || { APPLE_WHY="The Mac's disk was not found."; return 1; }
    # Another system has its boot loader in this boot part already.
    other=$(mktemp -d)
    mount -o ro "$EFI_PART" "$other" || { rmdir "$other"; APPLE_WHY="The boot part $EFI_PART cannot be read."; return 1; }
    if [ -n "$(find "$other" -maxdepth 3 -ipath "$other/EFI/BOOT/BOOTAA64.EFI")" ]; then
        umount "$other"; rmdir "$other"
        APPLE_WHY="There is a system in this boot part already, and Setup does not replace it.\n\nFor one more system, run the Asahi installer in macOS again: each system gets a boot part of its own."
        return 1
    fi
    umount "$other"; rmdir "$other"
}

apple_choose() {
    local v=() first n ss
    if ! apple_check; then
        kb_msg "Setup" "$APPLE_WHY" 13 66
        return 1
    fi
    ss=$(blockdev --getss "$DISK")
    while read -r first n; do
        v+=("$first:$n" "$(gib $((n * ss))) of free space")
    done < <(apple_free "$DISK")
    if [ ${#v[@]} -eq 0 ]; then
        kb_msg "Setup" "There is no free space on this Mac's disk: at least $APPLE_MIN_GB GB that belong to no partition.\n\nMake room with the Asahi installer in macOS. Do not use Disk Utility or another partitioning program for it: damage to Apple's partitions means restoring the whole Mac." 14 66
        return 1
    fi
    n=$(kb_dialog --title " Where to install " --ok-label "Next" --cancel-label "Cancel" --no-tags \
        --menu "Megabyte goes into free space. macOS and everything else on\nthe disk stays as it is." 13 66 4 "${v[@]}") || return 1
    APPLE_FIRST=${n%:*} APPLE_SECTORS=${n#*:}
}
