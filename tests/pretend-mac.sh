# A pretended disk of a Mac with Apple's chips, for the tests here (sourced).
# Needs T (a directory for the disk) and makes $T/disk, $T/dt (what the boot
# loader tells) and L (its loop device). sums FIRST SECTORS: everything outside.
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
sums() { # sums FIRST SECTORS [FIRST SECTORS]: a checksum of everything else (not the tables)
    python3 - "$T/disk" "$@" <<'P'
import hashlib, os, sys
f = open(sys.argv[1], "rb", buffering=0); v = [int(a) * 4096 for a in sys.argv[2:]]
size = os.fstat(f.fileno()).st_size
h = hashlib.sha256(); at = 6 * 4096; parts = []
for a, n in sorted(zip(v[::2], v[1::2])):
    parts.append((at, a)); at = a + n
parts.append((at, size - 5 * 4096))
for lo, hi in parts:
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
