#!/bin/bash
# The sound routing of lib.sh (kb_sound_to, kb_mixer, kb_sound_follow), without
# any real sound or Bluetooth: the programs it calls (amixer, bluetoothctl,
# pw-dump, wpctl) are stand-ins that answer from files here. So it runs anywhere.
set -u
here=$(cd "$(dirname "$0")/../.." && pwd)
work=$(mktemp -d); export HOME="$work" XDG_RUNTIME_DIR="$work/run"
mkdir -p "$work/run" "$work/bin"; export PATH="$work/bin:$PATH"
export KB_LIB=/dev/null   # (lib.sh only needs its own functions here)
bad=0
ok() { if eval "$2"; then echo "ok      $1"; else bad=1; echo "WRONG   $1"; fi; }
MAC=00:AA:01:01:00:24

stub() { printf '#!/bin/bash\n%s\n' "$2" > "$work/bin/$1"; chmod +x "$work/bin/$1"; }
# A fake mixer: its controls come from $work/scontents, sget succeeds for a listed one.
stub amixer 'case "$*" in
  *scontents*) cat "'"$work"'/scontents" 2>/dev/null ;;
  *sget*) c=$(echo "$*" | sed -E "s/.*sget //; s/ .*//"); grep -q "control .$c" "'"$work"'/scontents" && echo "  Front Left: Playback 50 [50%]" || exit 1 ;;
  *sset*) exit 0 ;;
esac'
# Bluetooth: connected or not, from a file.
stub bluetoothctl 'case "$1 $2" in
  "info"*) echo "Name: Testphones"; cat "'"$work"'/connected" 2>/dev/null || echo "Connected: no" ;;
esac'
# PipeWire's catalogue: one sink for the headphones, one for the computer.
stub pw-dump 'cat "'"$work"'/pwdump" 2>/dev/null || echo "[]"'
stub wpctl 'case "$1" in set-default) echo "$2" >> "'"$work"'/wpctl.log" ;; esac'
stub pw-cli 'true'
cat > "$work/pwdump" <<JSON
[ {"id":7,"info":{"props":{"media.class":"Audio/Sink","priority.session":1000}}},
  {"id":42,"info":{"props":{"media.class":"Audio/Sink","api.bluez5.address":"$MAC"}}} ]
JSON
run() { ( . "$here/rootfs/usr/lib/kilobyte/lib.sh" >/dev/null 2>&1; eval "$1" ); }

echo "== PipeWire (Macs with Apple's chips)"
# kb_pipewire wants a real socket at this path
python3 -c 'import socket,sys; socket.socket(socket.AF_UNIX).bind(sys.argv[1])' "$work/run/pipewire-0"
rm -f "$work/wpctl.log" "$HOME/.asoundrc"
ok "sound to the headphones picks their PipeWire sink"  'run "kb_sound_to $MAC"; grep -qx 42 "$work/wpctl.log"'
ok "sound back to the computer picks the local sink"    'run "kb_sound_to local"; tail -1 "$work/wpctl.log" | grep -qx 7'
ok "PipeWire writes no .asoundrc"                        '[ ! -e "$HOME/.asoundrc" ]'
# a BlueALSA setting from an older Megabyte would send all sound to nowhere
printf 'defaults.bluealsa.device "%s"\npcm.!default bluealsa\nctl.!default bluealsa\n' "$MAC" > "$HOME/.asoundrc"
cp "$HOME/.asoundrc" "$HOME/.asoundrc.away"
ok "an old BlueALSA setting is cleared"                  'run kb_sound_follow; [ ! -e "$HOME/.asoundrc" ] && [ ! -e "$HOME/.asoundrc.away" ]'
echo 'pcm.!default { type hw card 1 }' > "$HOME/.asoundrc"
ok "but one written by hand stays"                       'run kb_sound_follow; grep -q "card 1" "$HOME/.asoundrc"'
rm -f "$HOME/.asoundrc"
rm -f "$work/run/pipewire-0"

echo "== BlueALSA (PCs)"
# only the headphones have a control, and not by a usual name
printf "Simple mixer control '%s - A2DP',0\n  Playback channels: Mono\n  Front Left: Playback 60 [60%%]\n" "$MAC" > "$work/scontents"
rm -f "$HOME/.asoundrc"
ok "sound to the headphones writes ~/.asoundrc for them" 'run "kb_sound_to $MAC"; grep -q "device \"$MAC\"" "$HOME/.asoundrc" && grep -q "pcm.!default bluealsa" "$HOME/.asoundrc"'
ok "the mixer finds their control by its name"           '[ "$(run "kb_mixer")" = "$MAC - A2DP" ]'
ok "the loudness is read and set through it"             'run "kb_volume set 40" && [ "$(run kb_volume\ get)" = 50 ]'
ok "sound back to the computer removes ~/.asoundrc"      'run "kb_sound_to local"; [ ! -e "$HOME/.asoundrc" ]'

echo "== switched-off headphones do not keep the sound (BlueALSA)"
run "kb_sound_to $MAC" >/dev/null
echo "Connected: no" > "$work/connected"
ok "while off, their .asoundrc is set aside"             'run kb_sound_follow; [ ! -e "$HOME/.asoundrc" ] && [ -e "$HOME/.asoundrc.away" ]'
echo "Connected: yes" > "$work/connected"
ok "back on, the sound goes to them again"               'run kb_sound_follow; [ -e "$HOME/.asoundrc" ] && grep -q "$MAC" "$HOME/.asoundrc"'

echo "== the usual mixer, when a sound card is there"
printf "Simple mixer control 'Master',0\n  Front Left: Playback 80 [80%%]\n" > "$work/scontents"
ok "a normal card is found as Master"                    '[ "$(run kb_mixer)" = Master ]'

rm -rf "$work"
[ $bad = 0 ] && echo "ALL OK"
exit $bad
