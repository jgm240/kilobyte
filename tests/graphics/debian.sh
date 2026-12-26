#!/bin/bash
# Do Debian's NVIDIA packages still work the way kb-graphics expects: the
# kernel module is built, the switch "glx" moves everything, the options reach
# the driver, and with the free driver nothing of NVIDIA's is loaded? As root
# in a container that may be thrown away (about 1 GB of packages):
#
#   docker run --rm -v "$PWD:/src:ro" debian:trixie bash /src/tests/graphics/debian.sh
set -u
G=/src/rootfs/usr/lib/kilobyte/kb-graphics bad=0
sed -i 's/^Components: main$/Components: main contrib non-free non-free-firmware/' /etc/apt/sources.list.d/debian.sources
export DEBIAN_FRONTEND=noninteractive
apt-get update -qq
apt-get install -y -qq --no-install-recommends nvidia-driver nvidia-kernel-dkms nvidia-detect linux-image-amd64 linux-headers-amd64 \
    udev systemd xserver-xorg-core > /tmp/log 2>&1 || { tail -n 40 /tmp/log; exit 1; }
k=$(ls /usr/lib/modules | head -n 1)
card=pci:v000010DEd00001C82sv00001043sd00000000bc03sc00i00
yes_() { if eval "$2"; then echo "ok      $1"; else bad=1; echo "WRONG   $1"; fi; }
echo "--- kernel $k"; ls -l "/usr/lib/modules/$k/updates/dkms/"; update-alternatives --query glx | grep -E '^(Value|Alternative|Best|Status)'
yes_ "the module is built" '[ -e "$(ls /usr/lib/modules/$k/updates/dkms/nvidia-current-drm.ko*)" ]'

# A made-up card, and a modprobe that says yes: only what is set counts here.
export KB_GRAPHICS_SYS=/tmp/sys KB_GRAPHICS_CMDLINE=/dev/null
d=$KB_GRAPHICS_SYS/bus/pci/devices/0000:01:00.0; mkdir -p $d $KB_GRAPHICS_SYS/bus/pci/drivers/nvidia/0000:01:00.0 /tmp/bin
echo 0x030000 > $d/class; echo 0x10de > $d/vendor; echo 0x1c82 > $d/device
printf '#!/bin/sh\nexit 0\n' > /tmp/bin/modprobe; chmod 755 /tmp/bin/modprobe

echo "--- NVIDIA's own"; PATH=/tmp/bin:$PATH "$G" start
loads=$(modprobe -S "$k" -n -v nvidia-drm 2>&1); echo "$loads"; modprobe -S "$k" -c | grep -E '^(blacklist|options).*(nvid|nouv)'
modinfo -k "$k" nvidia-current-drm | grep ^parm
yes_ "nouveau keeps out of the way" 'modprobe -S $k -c | grep -qx "blacklist nouveau"'
yes_ "the card means NVIDIA's" 'modprobe -S $k -b -n -v $card 2>&1 | grep -q nvidia'
yes_ "it is loaded at the start" 'grep -qs nvidia-drm /etc/modules-load.d/nvidia.conf'
yes_ "its modeset option exists" 'modinfo -k $k nvidia-current-drm | grep -q "^parm: *modeset:"'
yes_ "its fbdev option exists" 'modinfo -k $k nvidia-current-drm | grep -q "^parm: *fbdev:"'
yes_ "X knows about it" 'grep -qs nvidia /usr/share/X11/xorg.conf.d/nvidia-drm-outputclass.conf && [ -e /usr/lib/xorg/modules/drivers/nvidia_drv.so ]'

echo "--- the free one"; echo free > /etc/kilobyte/graphics 2>/dev/null || { mkdir -p /etc/kilobyte; echo free > /etc/kilobyte/graphics; }
PATH=/tmp/bin:$PATH "$G" start
modprobe -S "$k" -b -n -v $card
yes_ "nouveau may be loaded" '! modprobe -S $k -c | grep -qx "blacklist nouveau"'
yes_ "the card means nouveau, not NVIDIA's" 'o=$(modprobe -S $k -b -n -v $card 2>&1); echo "$o" | grep -q nouveau && ! echo "$o" | grep -q nvidia'
yes_ "nothing is loaded at the start" '[ ! -e /etc/modules-load.d/nvidia.conf ]'
yes_ "X does not know about it" '[ ! -e /usr/share/X11/xorg.conf.d/nvidia-drm-outputclass.conf ]'

echo "--- the names"; systemd-hwdb update
for x in "10de 1c82" "10de 2684" "1002 73bf" "1002 9442" "8086 3e9b" "15ad 0405" "1234 1111"; do
    echo "0x${x% *}" > $d/vendor; echo "0x${x#* }" > $d/device; "$G" cards
done
echo "--- the service"; mkdir -p /usr/lib/kilobyte; cp "$G" /usr/lib/kilobyte/
cp /src/rootfs/etc/systemd/system/kilobyte-graphics.service /etc/systemd/system/
systemctl enable kilobyte-graphics.service
said=$(systemd-analyze verify --man=no default.target kilobyte-graphics.service 2>&1); echo "$said" | head -n 20
yes_ "it goes in without a circle" '! echo "$said" | grep -qiE "cycle|kilobyte-graphics"'
[ $bad = 0 ] && echo "All right."
exit $bad
