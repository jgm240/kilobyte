ok() { if [[ "$2" == $3 ]]; then echo "ok    $1"; else echo "WRONG $1: $2"; bad=1; fi; }
bad=0
# (in run.sh's container) A computer joins corp.test, and people from there use it.
cat > /usr/local/bin/systemctl <<'S'
#!/bin/sh
case "$*" in *restart*sssd*) pkill sssd; sleep 1; rm -f /run/sssd.pid; sssd -D 2>/dev/null ;; *disable*sssd*) pkill sssd ;; esac; exit 0
S
chmod +x /usr/local/bin/systemctl; useradd -m local; for g in input render netdev bluetooth; do groupadd -f $g; done; echo 0123456789abcdef > /etc/machine-id
D=/k/kb-domain
ok "a wrong password does not join" "$(echo wrong | $D join corp.test Administrator >/dev/null 2>&1; echo $?) [$($D status)]" "1 [[]]"
# (that installed what is needed, too: nothing of it was here before)
ok "a domain that is not there" "$($D look nowhere.test 2>&1)" "No domain nowhere.test was found*"
ok "one that is" "$($D look corp.test 2>&1 | tr '\n' ' ')" "corp.test dc1.corp.test*"
ok "joining" "$(echo "$ADMINPW" | $D join corp.test Administrator 2>&1 | tail -n 1)" "This computer is in corp.test now."
ok "it knows that" "$($D status)" "corp.test"
ok "the settings are root's" "$(stat -c %a /etc/sssd/sssd.conf)" 600
ok "a name of its own in the domain" "$(grep authid /etc/sssd/sssd.conf)" 'ldap_sasl_authid = KB-01234567$'
ok "it knows Erika" "$(getent passwd erika)" "erika:*:/home/erika:/bin/bash"
getent passwd erika > /dev/null || { ps ax | grep '[s]ssd'; sssctl config-check; tail -n 15 /var/log/sssd/*.log; }
ok "she logs in" "$(echo "$USERPW" | pamtester login erika authenticate acct_mgmt setcred open_session 2>&1 | tail -n 1)" "*sucessfully opened a session*"
ok "and has a home folder" "$(stat -c '%U' /home/erika 2>&1)" erika
ok "not with a wrong password" "$(echo nope | pamtester login erika authenticate 2>&1 | tail -n 1)" "*Authentication failure*"
ok "nor somebody who was switched off" "$(echo "$USERPW" | pamtester login gone authenticate acct_mgmt >/dev/null 2>&1; echo $?)" 1
check() { printf '%s' "$1" | su erika -s /bin/bash -c "python3 /k/py/pamcheck.py erika"; echo "$?"; }
ok "the lock screen: right, wrong and empty" "$(check "$USERPW")$(check nope)$(check '')" 011
cat > /tmp/login.py <<'P'
# the groups somebody gets who logs in at the console
import os, pty, select, time
pid, fd = pty.fork()
if pid == 0:
    os.execvp("login", ["login", "erika"])
def read(t):
    out, end = b"", time.time() + t
    while time.time() < end:
        if select.select([fd], [], [], .3)[0]:
            try:
                out += os.read(fd, 4096)
            except OSError:
                break
    return out.decode(errors="replace").replace("\r", "")
read(3); os.write(fd, os.environ["USERPW"].encode() + b"\n"); read(4)
os.write(fd, b"id -Gn; pwd\n"); print(" ".join(read(3).split()))
P
got=$(python3 /tmp/login.py)
for g in audio video input plugdev /home/erika; do ok "after the login she has $g" "$got" "*$g*"; done
ok "but not the rights of an administrator" "$([[ " $got " == *" sudo "* ]] && echo yes || echo no)" no
pkill -x sssd; sleep 1; echo "127.0.0.1 dc1.corp.test" >> /etc/hosts; : > /etc/resolv.conf; rm -f /run/sssd.pid; sssd -D; sleep 3
ok "without a connection, too" "$(echo "$USERPW" | pamtester login erika authenticate 2>&1 | tail -n 1)" "*successfully authenticated*"
ok "leaving" "$($D leave 2>&1 | head -n 1) [$($D status)]" "This computer is on its own again.* [[]]"
exit $bad
