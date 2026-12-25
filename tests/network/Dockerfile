FROM debian:trixie
RUN apt-get update -q && DEBIAN_FRONTEND=noninteractive apt-get install -y -q --no-install-recommends samba-ad-dc samba-ad-provision samba winbind krb5-user python3 libpam-modules pamtester sudo procps bind9-dnsutils hostname smbclient login >/dev/null; which samba smbd pamtester
