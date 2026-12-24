#!/bin/bash
# Setup for Macs with Apple's chips, tried on a pretended Mac disk (4096-byte
# sectors, Apple's partitions before and after the free space). Needs a
# privileged container, not a Mac:
#
#   docker run --rm --privileged -v "$PWD:/src:ro" debian:trixie bash -c \
#       "apt-get update -qq; apt-get install -y -qq fdisk python3 e2fsprogs dosfstools udev >/dev/null; bash /src/tests/setup-apple.sh"
set -u
cd "$(dirname "$0")/.."
mount -t devtmpfs dev /dev                 # (partitions appear only in the real one)
T=$(mktemp -d) fails=0
export APPLE_DT=$T/dt APPLE_SAVE=$T APPLE_MIN_GB=12
mkdir -p "$T/dt/chosen"
kb_msg() { echo "[message] $2" | head -n 1; }
kb_dialog() { echo "$PICK"; }
. rootfs/usr/lib/kilobyte/setup-apple.sh
ok() { if eval "$2"; then echo "ok    $1"; else echo "FAIL  $1   ($2)"; fails=$((fails + 1)); fi; }

IBOOT=69646961-6700-11AA-AA11-00306543ECAC APFS=7C3457EF-0000-11AA-AA11-00306543ECAC
REC=52637672-7900-11AA-AA11-00306543ECAC ESP=C12A7328-F81F-11D2-BA4B-00A0C93EC93B
mac() { # mac: a disk of 60 GB as after "UEFI environment only"; room in the middle
    rm -f "$T/disk"; truncate -s 60G "$T/disk"
    sfdisk -q --sector-size 4096 "$T/disk" <<EOF
label: gpt
unit: sectors
first-lba: 6
start=6, size=128000, type=$IBOOT, name="iBootSystemContainer"
start=128006, size=5000000, type=$APFS, name="Container"
start=5128006, size=640000, type=$APFS
start=5768006, size=128000, type=$ESP, name="EFI - MEGAB"
start=14417920, size=1310700, type=$REC, name="RecoveryOSContainer"
EOF
    # something in all of them, at both ends
    for r in 6:128000 128006:5000000 5128006:640000 14417920:1310700; do
        for at in ${r%:*} $((${r%:*} + ${r#*:} - 64)); do
            dd if=/dev/urandom of="$T/disk" bs=4096 seek=$at count=64 conv=notrunc status=none
        done
    done
    L=$(losetup -b 4096 -P -f --show "$T/disk"); sleep 1
    mkfs.vfat -F 32 -n BOOT "${L}p4" >/dev/null
    printf 'apple,j313\0apple,t8103\0apple,arm-platform\0' > "$T/dt/compatible"
    printf '%s\0' "$(sfdisk --part-uuid "$L" 4 | tr A-Z a-z)" > "$T/dt/chosen/asahi,efi-system-partition"
}
sums() { # everything outside of FIRST..FIRST+N and the tables themselves
    python3 - "$T/disk" "$1" "$2" <<'P'
import hashlib, os, sys
f = open(sys.argv[1], "rb", buffering=0); a, n = int(sys.argv[2]) * 4096, int(sys.argv[3]) * 4096
size = os.fstat(f.fileno()).st_size
h = hashlib.sha256()
for lo, hi in ((6 * 4096, a), (a + n, size - 5 * 4096)):
    p = lo
    while p < hi:                         # (the disk is nearly all holes: jump over them)
        try: p = os.lseek(f.fileno(), p, os.SEEK_DATA)
        except OSError: break
        if p >= hi: break
        e = min(os.lseek(f.fileno(), p, os.SEEK_HOLE), hi)
        while p < e:
            b = os.pread(f.fileno(), min(1 << 20, e - p), p)
            if b.strip(b"\0"): h.update(b"%d" % p + b)
            p += len(b)
print(h.hexdigest())
P
}

mac
ok "it knows a Mac" is_apple
ok "the boot part it came from" '[ "$(apple_esp)" = "${L}p4" ]'
read -r F N < <(apple_free "$L")
ok "one free place, between the partitions" '[ "$(apple_free "$L" | wc -l)" = 1 ] && [ $F -ge 5896006 ] && [ $((F + N)) -le 14417920 ]'
ok "from and to whole mebibytes" '[ $((F % 256)) = 0 ] && [ $((N % 256)) = 0 ] && [ $((14417920 - F - N)) -lt 256 ]'
sync; before=$(sums $F $N); table=$(apple_table "$L")
D=$(apple_add "$L" "$F" "$N" 2>"$T/log") || cat "$T/log"
ok "the new partition is there" '[ -b "$D" ] && [ "$D" = "${L}p6" ]'
ok "all others are as they were" '[ "$(apple_table "$L" | grep -v " megabyte$")" = "$table" ]'
ok "it may be formatted" 'apple_is_ours "$D" $F $N'
for p in 1 2 3 4 5; do ok "partition $p may not" '! apple_is_ours "${L}p$p" $F $N'; done
apple_is_ours "$D" $F $N && mkfs.ext4 -q -L kilobyte "$D"; sync
ok "not one byte outside of it is different" '[ "$(sums $F $N)" = "$before" ]'
ok "no room is left for a second time" '! apple_add "$L" "$F" "$N" 2>/dev/null'
losetup -d "$L"

mac
ok "an occupied place is refused" '! apple_add "$L" 128006 4000000 2>/dev/null'
ok "half in a partition: refused" '! apple_add "$L" $((F - 256)) $N 2>/dev/null && ! apple_add "$L" $F $((N + 256)) 2>/dev/null'
ok "nothing was written by that" '[ "$(apple_table "$L")" = "$(sed "s/X/X/" <<< "$(apple_table "$L")")" ] && [ "$(apple_table "$L" | wc -l)" = 5 ]'
PICK="$F:$N"
ok "the questions find it all" 'apple_choose && [ "$DISK" = "$L" ] && [ "$EFI_PART" = "${L}p4" ] && [ "$APPLE_FIRST $APPLE_SECTORS" = "$F $N" ]'
M=$(mktemp -d); mount "${L}p4" "$M"; mkdir -p "$M/EFI/BOOT"; echo x > "$M/EFI/BOOT/BOOTAA64.EFI"; umount "$M"
ok "another system's boot part is left alone" '! apple_choose >/dev/null'
printf '%s\0' 11111111-2222-3333-4444-555555555555 > "$T/dt/chosen/asahi,efi-system-partition"
ok "an unknown boot part: no" '! apple_choose >/dev/null'
rm "$T/dt/chosen/asahi,efi-system-partition"
ok "no boot part: no" '! apple_choose >/dev/null'
APPLE_MIN_GB=40
ok "too little room is no room" '[ -z "$(apple_free "$L")" ]'
APPLE_MIN_GB=12
losetup -d "$L"
rm -f "$T/disk"; truncate -s 60G "$T/disk"; L=$(losetup -b 4096 -P -f --show "$T/disk")
ok "an empty disk is not taken for a Mac's" '[ -z "$(apple_free "$L" 2>/dev/null)" ] && ! apple_add "$L" 256 4000000 2>/dev/null'
losetup -d "$L"
printf 'raspberrypi,5\0brcm,bcm2712\0' > "$T/dt/compatible"
ok "a Raspberry Pi is no Mac" '! is_apple'
rm -rf "$T"
echo "$fails failed"; [ $fails = 0 ]
