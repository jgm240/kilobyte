# A computer for tests/desktop: an X server without a screen, and programs that
# are not Megabyte's own.
FROM debian:trixie
RUN apt-get update -qq && DEBIAN_FRONTEND=noninteractive apt-get install -y -qq --no-install-recommends xvfb xdotool xclip x11-utils python3 python3-tk ffmpeg procps > /dev/null
