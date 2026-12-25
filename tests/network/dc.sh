# (in run.sh's container) A domain controller: Samba as Active Directory for corp.test.
rm -f /etc/samba/smb.conf
samba-tool domain provision --realm=CORP.TEST --domain=CORP --server-role=dc --dns-backend=SAMBA_INTERNAL --adminpass="$ADMINPW" > /tmp/prov 2>&1 || { tail -5 /tmp/prov; exit 1; }
sed -i "/\[global\]/a dns forwarder = 127.0.0.11" /etc/samba/smb.conf
samba -F --no-process-group > /tmp/samba.log 2>&1 &
for _ in $(seq 40); do host -t SRV _ldap._tcp.corp.test 127.0.0.1 2>/dev/null | grep -q dc1 && break; sleep 1; done
samba-tool user create erika "$USERPW" --given-name=Erika --surname=Muster; samba-tool user create gone "$USERPW"; samba-tool user disable gone
echo ready; wait
