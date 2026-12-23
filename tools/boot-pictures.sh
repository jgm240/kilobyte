#!/bin/bash
# Start an image in an emulator and take pictures of its screen, to see
# whether it really starts (GitHub does this for Megabyte, see
# .github/workflows/images.yml):
#
#   tools/boot-pictures.sh IMAGE.iso OUT-DIR [bios|uefi]
#
# Needs qemu-system-x86_64 (and OVMF for uefi); quick only with /dev/kvm.
set -euo pipefail
iso=$1 out=$2 how=${3:-bios}
mkdir -p "$out"
sock=$(mktemp -u)
args=(-m 3072 -smp 2 -cdrom "$iso" -boot d -vga std -display none -monitor "unix:$sock,server,nowait" -nic user,model=virtio-net-pci -usb -device usb-tablet)
[ ! -w /dev/kvm ] || args+=(-enable-kvm -cpu host)
if [ "$how" = uefi ]; then
    args+=(-drive if=pflash,format=raw,readonly=on,file=/usr/share/OVMF/OVMF_CODE_4M.fd)
fi
qemu-system-x86_64 "${args[@]}" &
vm=$!
trap 'kill $vm 2>/dev/null || true' EXIT
start=$(date +%s)
shot() { # shot SECONDS: the screen that long after the start
    local wait=$(($1 - ($(date +%s) - start)))
    [ $wait -le 0 ] || sleep $wait
    echo "screendump $out/$how-$(printf %03d "$1").ppm" | socat - "UNIX-CONNECT:$sock" > /dev/null || true
}
for t in 3 8 10 12 14 17 20 24 28 33 40 50 65 90; do shot $t; done
sleep 1
for f in "$out/$how"-*.ppm; do
    ffmpeg -loglevel error -y -i "$f" "${f%.ppm}.png" && rm "$f"
done
ls "$out"
