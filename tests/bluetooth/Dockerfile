# The computer of tests/bluetooth: what the image for Macs has (PipeWire), what
# the one for PCs has (BlueALSA), and pretended headphones.
FROM debian:forky
RUN apt-get update -qq && DEBIAN_FRONTEND=noninteractive apt-get install -y -qq --no-install-recommends systemd-sysv dbus dbus-user-session libpam-systemd \
    bluez bluez-alsa-utils libasound2-plugin-bluez alsa-utils bluez-test-tools python3-bumble ffmpeg python3 sudo procps kmod \
    pipewire pipewire-alsa pipewire-pulse wireplumber libspa-0.2-bluetooth > /dev/null
RUN useradd -m -s /bin/bash -G audio,bluetooth ann && systemctl mask getty@.service console-getty.service bluealsa-aplay.service
