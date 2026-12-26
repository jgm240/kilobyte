# Two of these are the computers of tests/cast.
FROM debian:trixie
RUN apt-get update -qq && DEBIAN_FRONTEND=noninteractive apt-get install -y -qq --no-install-recommends systemd-sysv systemd-resolved udev dbus \
    wpasupplicant iw rfkill iproute2 iputils-ping procps sudo kmod python3 ffmpeg xvfb x11-utils alsa-utils netbase > /dev/null
RUN useradd -m -s /bin/bash -G users,netdev,audio,video ann && systemctl mask getty@.service console-getty.service systemd-udev-trigger.service \
    && systemctl enable systemd-networkd
