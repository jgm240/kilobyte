#!/bin/bash
# Start an image in an emulator and take pictures of its screen, to see
# whether it really starts (GitHub does this for Megabyte, see
# .github/workflows/images.yml):
#
#   tools/boot-pictures.sh IMAGE.iso OUT-DIR [bios|uefi|arm|arm-disk]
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
run=qemu-system-x86_64 times="3 8 10 12 14 17 20 24 28 33 40 50 65 90"
if [ "$how" = arm ] || [ "$how" = arm-disk ]; then
    # A 64-bit ARM computer with UEFI, from a stick or from the disk of
    # tests/install-apple.sh. Without an accelerator it is slow.
    run=qemu-system-aarch64 times="10 30 60 90 120 160 200 250 300 360 420 500 600"
    fw=/usr/share/AAVMF/AAVMF_CODE.fd
    args=(-M virt -cpu max -m 3072 -smp 4 -bios "$fw"
          -device virtio-gpu-pci -display none -serial "file:$out/$how-serial.txt" -monitor "unix:$sock,server,nowait" -nic user,model=virtio-net-pci -device qemu-xhci -device usb-kbd -device usb-tablet)
    if [ "$how" = arm ]; then
        args+=(-drive "if=none,id=cd,file=$iso,format=raw,readonly=on" -device virtio-scsi-pci -device scsi-cd,drive=cd)
    else
        args+=(-drive "if=none,id=hd,file=$iso,format=raw,snapshot=on" -device virtio-blk-pci,drive=hd,logical_block_size=4096,physical_block_size=4096)
    fi
    [ ! -w /dev/kvm ] || args+=(-enable-kvm -cpu host)
fi
$run "${args[@]}" &
vm=$!
trap 'kill $vm 2>/dev/null || true' EXIT
start=$(date +%s)
shot() { # shot SECONDS: the screen that long after the start
    local wait=$(($1 - ($(date +%s) - start)))
    [ $wait -le 0 ] || sleep $wait
    echo "screendump $out/$how-$(printf %03d "$1").ppm" | socat - "UNIX-CONNECT:$sock" > /dev/null || true
}
for t in $times; do shot $t; done
# Then somebody types: is the desktop on its X server, and does a program get a
# window there? (US keyboard; ARM without an accelerator is too slow for it.)
keys() { # keys NAME...: press keys, as QEMU calls them
    local k
    for k in "$@"; do
        echo "sendkey $k" | socat - "UNIX-CONNECT:$sock" > /dev/null || true
        sleep 0.12
    done
}
words() { # words TEXT: type it (small and capital letters, digits, and /.- )
    local i c
    for ((i = 0; i < ${#1}; i++)); do
        c=${1:i:1}
        case $c in
            [A-Z]) keys "shift-${c,,}" ;;
            " ")   keys spc ;;
            /)     keys slash ;;
            .)     keys dot ;;
            -)     keys minus ;;
            *)     keys "$c" ;;
        esac
    done
}
if [ "$how" = bios ] || [ "$how" = uefi ]; then
    now() { echo $(($(date +%s) - start)); }
    keys meta_l; sleep 1.5; words terminal; sleep 1; keys ret; sleep 3
    words "ls /tmp/.X11-unix"; keys ret; sleep 0.5
    words "tail -n 8 .cache/megabyte-x.log .cache/megabyte.log"; keys ret; sleep 1.5
    shot "$(now)"
    keys meta_l; sleep 1.5; words browser; sleep 1; keys ret; sleep 14
    shot "$(now)"; sleep 8; shot "$(now)"
    # The end of the session: the X server ends as well, the live system logs in
    # again and there is a new desktop.
    keys meta_l; sleep 1.5; words terminal; sleep 1; keys ret; sleep 3
    words "pkill megabyte"; keys ret; sleep 5; shot "$(now)"; sleep 10; shot "$(now)"
fi
sleep 1
for f in "$out/$how"-*.ppm; do
    ffmpeg -loglevel error -y -i "$f" "${f%.ppm}.png" && rm "$f"
done
ls "$out"
