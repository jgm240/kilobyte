#!/bin/bash
# kbupdate-mac's machine, tried on a pretend Megabyte disk (a file) instead of a
# real partition: Megabyte's kernel (from the Docker image mb-mac, the same as
# on the Macs), the machine's first program, and the update script.
#
#   tests/vm-test.sh check     download and check; the disk is opened read only
#   tests/vm-test.sh update    the whole update, Megabyte's own updater included
#
# The disk is set to an older Megabyte of the test channel. Needs Docker (with
# mb-mac and mb-rust) and e2fsprogs from Homebrew. Works in
# ~/Library/Caches/kbupdate-mac-test; changes nothing else.
set -eu
MODE=${1:-check}
HERE=$(cd "$(dirname "$0")/.." && pwd)
REPO=$(cd "$HERE/.." && pwd)
W=$HOME/Library/Caches/kbupdate-mac-test
MKFS=/opt/homebrew/opt/e2fsprogs/sbin/mkfs.ext4
OLD=47fc5da1627a24ac9e0a607935374a9ba6d2303f
mkdir -p "$W/rd/modules"
cd "$W"

if [ ! -s vmlinuz ] || [ ! -s rootfs.tar ]; then
    echo "- kernel, drivers and a pretend Megabyte (once)"
    docker rm -f kbvm-src >/dev/null 2>&1 || true
    docker run --name kbvm-src -v "$REPO/rootfs:/kb:ro" mb-mac bash -c '
        set -e
        apt-get update -qq >/dev/null 2>&1 || true
        DEBIAN_FRONTEND=noninteractive apt-get install -y -qq --no-install-recommends busybox iproute2 curl ca-certificates >/dev/null
        cp -r /kb/usr/lib/kilobyte /usr/lib/ && cp -r /kb/usr/share/kilobyte /usr/share/ && cp /kb/usr/bin/kilobyte /usr/bin/
        mkdir -p /etc/kilobyte /boot/efi
        echo megabyte > /etc/kilobyte/variant; echo test > /etc/kilobyte/channel; : > /etc/kilobyte/apple'
    v=$(docker run --rm mb-mac ls /lib/modules)
    docker cp "kbvm-src:/boot/vmlinuz-$v" vmlinuz
    : > rd/modules/order
    for m in lib/crc/crc16 fs/mbcache fs/jbd2/jbd2 fs/ext4/ext4 drivers/block/virtio_blk fs/nls/nls_cp437 fs/nls/nls_ascii fs/fat/fat fs/fat/vfat; do
        docker cp "kbvm-src:/lib/modules/$v/kernel/$m.ko.xz" rd/modules/
        basename "$m.ko.xz" >> rd/modules/order
    done
    docker export kbvm-src -o rootfs.tar
    docker rm kbvm-src >/dev/null
fi

echo "- a fresh pretend disk at $OLD (test channel) and a boot partition"
# the package list of the test channel, less one, so that the update installs it
for f in packages packages-pc packages-apple packages-accessibility packages-megabyte; do
    git -C "$REPO" show "origin/megabyte-test:image/$f.txt"
done | sed 's/#.*//' | xargs -n 1 | sort -u | grep -vx libspa-0.2-bluetooth > packages.txt
rm -f disk.img esp.img
"$MKFS" -q -F -L megabyte disk.img 3G
docker run --rm --privileged -v "$W:/w" mb-mac bash -c "
    set -e; mkdir -p /m; mount -o loop /w/disk.img /m; tar -x -C /m -f /w/rootfs.tar
    cp /w/packages.txt /m/usr/share/kilobyte/packages.txt; echo $OLD > /m/usr/share/kilobyte/commit
    sync; umount /m
    truncate -s 64M /w/esp.img; mkfs.vfat -F 32 -n TESTESP /w/esp.img >/dev/null"

echo "- the start-up files"
cp "$HERE/init/kbvm-init" rd/init
cp "$HERE/guest/kbvm.sh" rd/kbvm.sh
(cd rd && find . | cpio -o -H newc 2>/dev/null | gzip -9 > ../initrd.gz)

echo "- the machine ($MODE)"
cmd="console=hvc0 loglevel=3 kbvm.mode=$MODE kbvm.esp=1"
ro=""; [ "$MODE" = check ] && { cmd="$cmd kbvm.ro=1"; ro=--readonly; }
"$HERE/build/kbupdate-mac.app/Contents/Resources/kbupdate-vm" vmlinuz initrd.gz "$cmd" disk.img $ro --esp esp.img > "run-$MODE.log" 2>&1 || true
grep -a '^KBVM' "run-$MODE.log" | grep -v '^KBVM progress' | cut -c1-200
grep -aq '^KBVM exit 0' "run-$MODE.log" || { echo "FAILED (the whole log: $W/run-$MODE.log)"; exit 1; }
if [ "$MODE" = update ]; then
    # what the update did, read from the disk afterwards
    docker run --rm --privileged -v "$W:/w" mb-mac bash -c '
        mkdir -p /m && mount -o loop,ro /w/disk.img /m
        echo "commit now: $(cat /m/usr/share/kilobyte/commit)"
        [ -x /m/usr/bin/megabyte ] && echo "desktop: $(chroot /m /usr/bin/megabyte --version 2>/dev/null | head -n 1)"
        umount /m'
fi
echo "OK"
