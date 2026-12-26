#!/bin/bash
# In a running Megabyte (tools/boot-pictures.sh, "card", puts it on a stick and
# starts it there): its screen and its sound go to itself over the network, with
# everything as it is in the image. What comes out is measured. RESULT lines go
# to the first serial port as well.
set -u
C="python3 /usr/lib/kilobyte/py/cast.py"
export KB_CAST_SELF=1
A=$XDG_RUNTIME_DIR B=/tmp/other; mkdir -p $B/home
say() { echo "RESULT $*"; echo "RESULT $*" | sudo tee /dev/ttyS0 > /dev/null; }
there() { XDG_RUNTIME_DIR=$B HOME=$B/home "$@"; }
until_() { for _ in $(seq 150); do [ "$($1 $C status | cut -f 1)" = "$2" ] && return 0; sleep 0.1; done; say "WRONG $1 is not \"$2\": $($1 $C status)"; return 1; }
here() { XDG_RUNTIME_DIR=$A "$@"; }
ip=$(ip -4 -o addr show scope global | awk '{sub("/.*", "", $4); print $4; exit}')
there $C receive; until_ there waiting
here $C send lan "$ip" Test sound=1 quality=720; until_ there ask; there $C answer yes; until_ there show
timeout 14 cat "$(there $C status | cut -f 2)" > /tmp/got.ts &
until_ here on; say "$(here $C status | tr '\t' ' ')"
[ -d /proc/asound/Screen ] && say "ok the sound card is there" || say "WRONG no sound card called Screen"
ffmpeg -loglevel error -y -f lavfi -i sine=frequency=1000:duration=6:sample_rate=48000 -af volume=12dB -ac 2 /tmp/tone.wav
timeout 7 aplay -q /tmp/tone.wav > /tmp/tone.log 2>&1
here $C stop; there $C stop; wait
say "$(ffprobe -loglevel fatal -show_entries stream=codec_name,width,height,sample_rate -of csv=p=0 /tmp/got.ts | grep . | sort -u | paste -sd ' ')"
hz=$(ffmpeg -loglevel fatal -i /tmp/got.ts -map 0:a -ac 1 -f s16le - | python3 -c '
import array, sys
d = array.array("h", sys.stdin.buffer.read()); best = 0
for i in range(0, len(d) - 48000, 24000):
    p = d[i:i + 48000]
    if max(p) > 2000: best = max(best, sum(1 for a, b in zip(p, p[1:]) if a < 0 <= b))
print(best)')
[ "${hz:-0}" -gt 950 ] && [ "${hz:-0}" -lt 1050 ] && say "ok the tone of 1000 Hz is heard ($hz)" || say "WRONG the tone of 1000 Hz: ${hz:-nothing}; $(tail -n 2 /tmp/tone.log | tr '\n' ' ')"
[ ! -e $A/kb-cast/asound.conf ] && say "ok sound is here again" || say "WRONG sound still goes there"
say "the end; $(tail -n 3 ~/.cache/kb-cast.log | tr '\n' ' ')"
