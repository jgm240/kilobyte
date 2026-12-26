# Remote desktops with real servers, in a container: xrdp (3389), and one that wants
# the log-in first, as Windows does (3390). $USERPW is bob's password.
export PYTHONDONTWRITEBYTECODE=1 XDG_RUNTIME_DIR=/tmp
R="python3 /k/py/rdp.py" bad=0
ok() { if [ "$2" = "$3" ]; then echo "ok    $1"; else echo "WRONG $1: \"$2\", not \"$3\""; bad=1; fi; }
like() { case $2 in *"$3"*) echo "ok    $1" ;; *) echo "WRONG $1: \"$2\" has no \"$3\""; bad=1 ;; esac; }
PW="$USERPW \"w\$ %/x: 1é"                 # (nothing in it may be taken for something else)
useradd -m -s /bin/bash bob; echo "bob:$PW" | chpasswd
echo 'exec xterm -geometry 70x20+0+0 -e sh -c "tee /tmp/typed"' > /home/bob/.xsession; chown bob /home/bob/.xsession
mkdir -p /run/dbus; dbus-daemon --system --fork 2>/dev/null; xrdp-sesman > /dev/null 2>&1; xrdp > /dev/null 2>&1
Xvfb :5 -screen 0 800x600x24 > /dev/null 2>&1 & Xvfb :6 -screen 0 1280x800x24 > /dev/null 2>&1 & sleep 1
winpr-hash3 -u bob -p "$PW" -f sam > /tmp/SAM
DISPLAY=:5 freerdp-shadow-cli3 /port:3390 /sec:nla /sam-file:/tmp/SAM > /tmp/shadow.log 2>&1 &
nc -lk 3392 > /dev/null & (while :; do echo hello | nc -l -N 3393 > /dev/null; done) &
for p in 3389 3390 3392; do for _ in $(seq 60); do nc -z localhost $p && break; sleep 0.2; done; done

like "xrdp answers" "$($R probe localhost 2>&1)" "tls	"
like "the one like Windows answers" "$($R probe localhost:3390 2>&1)" "tls	"
like "nothing switched on" "$($R probe localhost:3399 2>&1)" "not switched on"
like "something else answers" "$($R probe localhost:3393 2>&1)" "no remote desktop"
like "no such computer" "$($R probe nowhere.invalid 2>&1)" "no computer of that name"
like "an option is no address" "$($R probe -oops 2>&1)" "not the name or address"
printf 'full address:s:pc.example:3390\r\nusername:s:CORP\\ann\r\ngatewayhostname:s:gw.example\r\ngatewayusagemethod:i:1\r\n' | iconv -t UTF-16 > /tmp/a.rdp
ok "a file from a company" "$($R read /tmp/a.rdp | tr '\t\n' '= ')" "address=pc.example:3390 user=ann domain=CORP gateway=gw.example "

seal() { $R probe "$1" | cut -f2 | sed 's/../&:/g; s/:$//'; }
A=$(seal localhost) B=$(seal localhost:3390)
connect() { # connect PORT PASSWORD CERTIFICATE: in the background, as $pid
    f=$(mktemp /tmp/args.XXXXXX)
    printf '%s\n' "/v:localhost:$1" /u:bob "/p:$2" "/cert:deny,fingerprint:sha256:$3" /size:80% +dynamic-resolution /title:There /wm-class:mb-remote -grab-keyboard > "$f"
    DISPLAY=:6 $R run "$f" > /tmp/log 2>&1 &
    pid=$!
}
seen() { for _ in $(seq 60); do DISPLAY=:6 xdotool search --name '^There$' > /dev/null 2>&1 && { echo yes; return; }; sleep 0.25; done; echo no; }
connect 3389 "$PW" "$A"
ok "xrdp in a window" "$(seen)" yes
ok "the file with the password is gone" "$(ls "$f" 2> /dev/null)" ""
ps ax -o args > /tmp/ps; like "FreeRDP runs" "$(cat /tmp/ps)" "xfreerdp3 /args-from:stdin"
ok "no list of processes shows the password" "$(grep -F "$USERPW" /tmp/ps)" ""
for _ in $(seq 60); do [ -e /tmp/typed ] && break; sleep 0.25; done; sleep 1.5
export DISPLAY=:6
xdotool search --name '^There$' windowfocus --sync; xdotool mousemove 200 150; sleep 0.3; xdotool click 1; sleep 0.3
xdotool type --delay 60 'Hello yz (9)?'; xdotool key Return; sleep 1.5
ok "typing" "$(cat /tmp/typed)" "Hello yz (9)?"
kill $pid; pkill xfreerdp3; wait $pid 2> /dev/null; sleep 1
connect 3390 "$PW" "$B"
ok "the one like Windows in a window" "$(seen)" yes
kill $pid; pkill xfreerdp3; wait $pid 2> /dev/null; sleep 1
connect 3390 wrong "$B"; wait $pid
like "a wrong password" "$(tail -n 1 /tmp/log)" "password is not right"
connect 3390 "$PW" "$A"; wait $pid
like "somebody else's certificate" "$(tail -n 1 /tmp/log)" "could not prove who it is"
ok "and he saw no window" "$(xdotool search --name '^There$' 2> /dev/null)" ""
[ $bad = 0 ] && echo "All right."
exit $bad
