#!/bin/sh
# Runs on the server as root, in the bundle scripts/deploy-relay.sh uploads:
#
#   sh install.sh <host> <ssh user> [relay-id [open-invites]]
#
# Without a relay id this is the server's main relay, qxp-relay. With one it
# is a second relay on the same host: the binary, the qxp-relay user, the web
# app and the host hardening are shared, and the relay gets its own unit,
# database, environment, limits and Caddy site block in /etc/caddy/sites.d/.
# Every step changes only what differs, so a second run changes nothing.
set -eu
HOST=$1
ADMIN=$2
ID=${3:-}
OPEN=${4:-}
case $OPEN in
'') ;;
open-invites) [ -n "$ID" ] || { echo "open-invites needs a relay id" >&2; exit 2; } ;;
*) echo "invalid option: $OPEN (only open-invites)" >&2; exit 2 ;;
esac
CHANGED=0
RESTART_CADDY=0
RESTART_NODE=0
# Where the relay listens and keeps its files, as scripts/deploy-relay.sh and
# the staged unit name them. One relay per id.
NAME=qxp-relay${ID:+-$ID}
DB=/var/lib/$NAME/relay.db
BIN=/usr/local/bin/qxp-relay
WWW=/var/www/qxp
LIMITS=/etc/$NAME-limits.env
ENVF=/etc/$NAME.env
UNIT=/etc/systemd/system/$NAME.service

# A relay with an id hangs its site block off the main relay's Caddyfile, so
# refuse before touching anything.
if [ -n "$ID" ] && ! grep -q 'import /etc/caddy/sites.d/' /etc/caddy/Caddyfile 2>/dev/null; then
    echo "/etc/caddy/Caddyfile does not import /etc/caddy/sites.d/; deploy the main relay first" >&2
    exit 2
fi

# Copies $1 to $2 with mode $3 if the contents differ; sets UPDATED and
# CHANGED. A failed write ends the script.
put() {
    UPDATED=0
    if [ -f "$2" ] && cmp -s "$1" "$2"; then
        return 0
    fi
    mkdir -p "$(dirname "$2")" || { echo "   cannot create $(dirname "$2")" >&2; exit 2; }
    install -m "$3" "$1" "$2.new" || { echo "   cannot install $2" >&2; exit 2; }
    mv -f "$2.new" "$2" || { echo "   cannot move $2 into place" >&2; exit 2; }
    echo "   updated $2"
    CHANGED=1
    UPDATED=1
}

# Stops and disables unit $1 if it is enabled or running.
off() {
    systemctl cat "$1" >/dev/null 2>&1 || return 0
    if [ "$(systemctl is-enabled "$1" 2>/dev/null)" = enabled ] || systemctl is-active -q "$1"; then
        if systemctl disable -q --now "$1" 2>/dev/null; then
            echo "   disabled $1"
            CHANGED=1
        else
            echo "   could not disable $1" >&2
        fi
    fi
}

# --- host ------------------------------------------------------------------

echo "== packages"
put caddy.asc /usr/share/keyrings/caddy.asc 0644
put caddy.sources /etc/apt/sources.list.d/caddy.sources 0644
put caddy.pref /etc/apt/preferences.d/caddy 0644
put apt.conf /etc/apt/apt.conf.d/51-qxp 0644
need=
for p in caddy ufw unattended-upgrades prometheus-node-exporter; do
    dpkg-query -W -f '${Status}' "$p" 2>/dev/null | grep -q 'ok installed' || need="$need $p"
done
if [ -n "$need" ]; then
    apt-get update -q
    # shellcheck disable=SC2086
    DEBIAN_FRONTEND=noninteractive apt-get install -y -q --no-install-recommends $need
    CHANGED=1
fi

echo "== ssh"
# Only $ADMIN may log in, with a key: refuse if that would lock everyone out.
[ "$ADMIN" != root ] || { echo "deploy as a sudo user, not root" >&2; exit 1; }
home=$(getent passwd "$ADMIN" | cut -d: -f6)
grep -Eq '^[[:space:]]*(ssh-ed25519|ssh-rsa|ecdsa-sha2|sk-)' "$home/.ssh/authorized_keys" 2>/dev/null || {
    echo "$ADMIN has no key in $home/.ssh/authorized_keys; not restricting ssh" >&2
    exit 1
}
{ cat sshd.conf; echo "AllowUsers $ADMIN"; } > sshd.full
SSHD=/etc/ssh/sshd_config.d/00-qxp.conf
if ! { [ -f "$SSHD" ] && cmp -s sshd.full "$SSHD"; }; then
    [ -f "$SSHD" ] && cp -p "$SSHD" sshd.old
    put sshd.full "$SSHD" 0644
    if sshd -t; then
        systemctl try-reload-or-restart ssh.service
    else
        if [ -f sshd.old ]; then cp -p sshd.old "$SSHD"; else rm -f "$SSHD"; fi
        echo "sshd rejected the new config; the previous one is back" >&2
        exit 1
    fi
fi

echo "== firewall"
# Set on every run: a firewall active before the first deploy keeps its own
# rules otherwise. Repeating these changes nothing.
ufw --force default deny incoming >/dev/null
ufw default allow outgoing >/dev/null
ufw default deny routed >/dev/null
# limit: allowed, at most 6 new connections per 30 s from one address.
ufw status | grep -q '^22/tcp .*LIMIT' || { ufw limit 22/tcp >/dev/null && echo "   limited 22/tcp" && CHANGED=1; }
for port in 80/tcp 443/tcp; do
    ufw status | grep -q "^$port .*ALLOW" || { ufw allow "$port" >/dev/null && echo "   allowed $port" && CHANGED=1; }
done
if ! ufw status | grep -q 'Status: active'; then
    ufw --force enable >/dev/null
    echo "   enabled ufw"
    CHANGED=1
fi
# Rules someone added by hand stay; say so.
other=$(ufw status | sed -n '/^--/,$p' | sed 1d | grep -Ev '^(22/tcp( \(v6\))? +LIMIT IN|(80|443)/tcp( \(v6\))? +ALLOW IN) ' | grep . || :)
[ -z "$other" ] || printf '   other firewall rules (not removed):\n%s\n' "$other" >&2
ufw status | grep -Eq '^22/tcp( \(v6\))? +ALLOW' && echo "   a 22/tcp ALLOW rule defeats the ssh limit: remove it" >&2

echo "== system"
put sysctl.conf /etc/sysctl.d/99-qxp.conf 0644
[ $UPDATED = 0 ] || sysctl -e -q --system >/dev/null
put modprobe.conf /etc/modprobe.d/99-qxp.conf 0644
put journald.conf /etc/systemd/journald.conf.d/99-qxp.conf 0644
[ $UPDATED = 0 ] || systemctl restart systemd-journald
# No crash reports: they would hold process memory.
if [ -f /etc/default/apport ] && grep -q '^enabled=1' /etc/default/apport; then
    sed -i 's/^enabled=.*/enabled=0/' /etc/default/apport
    echo "   disabled apport"
    CHANGED=1
fi
if systemctl cat apport.service >/dev/null 2>&1 && [ "$(systemctl is-enabled apport.service 2>/dev/null)" != masked ]; then
    systemctl mask -q --now apport.service
    echo "   masked apport.service"
    CHANGED=1
fi
off apport-autoreport.path
off apport-autoreport.timer
# Services a single-purpose VM does not need.
if ! (command -v multipath >/dev/null && multipath -ll 2>/dev/null | grep -q .); then
    off multipathd.socket
    off multipathd.service
fi
# Installed snaps are files here; `snap list` would hang once snapd is off.
if ! ls /var/lib/snapd/snaps/*.snap >/dev/null 2>&1; then
    off snapd.socket
    off snapd.service
    off snapd.seeded.service
    off snapd.apparmor.service
    off lxd-installer.socket
fi
for u in ModemManager.service udisks2.service iscsid.socket open-iscsi.service \
    fwupd-refresh.timer motd-news.timer vgauth.service open-vm-tools.service; do
    off "$u"
done
# The lxd group is root-equivalent.
if id -nG "$ADMIN" | grep -qw lxd; then
    gpasswd -d "$ADMIN" lxd >/dev/null
    echo "   removed $ADMIN from group lxd"
    CHANGED=1
fi

# --- metrics ----------------------------------------------------------------

echo "== metrics"
# One bearer token per host for the metrics endpoints Caddy serves: the
# relay's /v0/metrics and node_exporter's /node-metrics. Written once, never
# overwritten; delete the file to mint a new one.
METRICS_ENV=/etc/qxp-relay-metrics.env
NEW_TOKEN=0
if ! grep -Eq '^QXP_METRICS_TOKEN=[0-9a-f]{32,}$' "$METRICS_ENV" 2>/dev/null; then
    (
        umask 077
        printf 'QXP_METRICS_TOKEN=%s\n' "$(head -c 32 /dev/urandom | od -An -tx1 | tr -d ' \n')" > "$METRICS_ENV"
    )
    echo "   wrote $METRICS_ENV"
    NEW_TOKEN=1
    CHANGED=1
fi
TOKEN=$(sed -n 's/^QXP_METRICS_TOKEN=//p' "$METRICS_ENV")
# node_exporter listens on loopback only; Caddy proxies it behind the token.
put node-exporter.conf /etc/systemd/system/prometheus-node-exporter.service.d/qxp.conf 0644
[ $UPDATED = 0 ] || RESTART_NODE=1
# The staged Caddyfile(s) carry the token as a placeholder, so the deployed
# file is the same on every run and Caddy restarts only on a real change.
for f in Caddyfile "$HOST.Caddyfile"; do
    [ -f "$f" ] || continue
    sed "s/__QXP_METRICS_TOKEN__/$TOKEN/g" "$f" > "$f.new" && mv "$f.new" "$f"
done

# --- qxp -------------------------------------------------------------------

if ! id qxp-relay >/dev/null 2>&1; then
    useradd --system --user-group --home-dir /var/lib/qxp-relay --no-create-home --shell /usr/sbin/nologin qxp-relay
    echo "   created user qxp-relay"
    CHANGED=1
fi

echo "== relay"
# The unit names the same relay paths this script does; the listen address is
# the one thing only the unit has, so it is read from there.
ADDR=$(sed -n 's/.*--listen \([^ ]*\).*/\1/p' "$NAME.service" | head -n 1)
[ -n "$ADDR" ] && grep -q "serve --db $DB --listen $ADDR" "$NAME.service" || {
    echo "$NAME.service and install.sh disagree on the relay paths" >&2
    exit 2
}
RESTART_RELAY=0
NEW_BIN=0
if [ -f "$BIN" ] && ! cmp -s qxp-relay "$BIN"; then
    cp -f "$BIN" "$BIN.prev"
fi
put qxp-relay "$BIN" 0755
[ $UPDATED = 0 ] || { RESTART_RELAY=1; NEW_BIN=1; }
put "$NAME.service" "$UNIT" 0644
[ $UPDATED = 0 ] || RESTART_RELAY=1
# open-invites: the relay hands out invites to anyone (§2.1 of SPEC.md).
{
    printf 'QXP_PUSH_SUBJECT=https://%s\n' "$HOST"
    [ -z "$OPEN" ] || printf 'QXP_OPEN_INVITES=1\n'
} > "$NAME.env"
put "$NAME.env" "$ENVF" 0644
[ $UPDATED = 0 ] || RESTART_RELAY=1
# The relay's limits are the operator's: written by the relay's first deploy
# only.
if [ -f "$NAME-limits.env" ] && [ ! -f "$LIMITS" ]; then
    put "$NAME-limits.env" "$LIMITS" 0644
    [ $UPDATED = 0 ] || RESTART_RELAY=1
fi
put caddy.conf /etc/systemd/system/caddy.service.d/qxp.conf 0644
[ $UPDATED = 0 ] || RESTART_CADDY=1
systemctl daemon-reload
systemctl enable -q "$NAME.service"
if [ $RESTART_NODE = 1 ]; then
    systemctl restart prometheus-node-exporter.service
else
    systemctl start prometheus-node-exporter.service
fi
if [ $RESTART_RELAY = 1 ] && [ -f "$BIN.prev" ]; then
    echo "   rollback: cp $BIN.prev $BIN && systemctl restart $NAME.service" >&2
fi
# The binary is shared by every relay on this host, so a new one restarts
# them all: a relay left alone would keep the old program in memory.
if [ $NEW_BIN = 1 ]; then
    for u in /etc/systemd/system/qxp-relay*.service; do
        [ -f "$u" ] || continue
        u=${u##*/}
        echo "   restarting $u"
        systemctl restart "$u"
    done
elif [ $RESTART_RELAY = 1 ]; then
    systemctl restart "$NAME.service"
else
    systemctl start "$NAME.service"
fi

if [ -z "$ID" ]; then
    echo "== web app"
    if ! { [ -d "$WWW" ] && diff -rq web "$WWW" >/dev/null 2>&1; }; then
        mkdir -p "$(dirname "$WWW")"
        rm -rf "$WWW.new" "$WWW.old"
        cp -r web "$WWW.new"
        chmod -R u=rwX,go=rX "$WWW.new"
        [ -d "$WWW" ] && mv "$WWW" "$WWW.old"
        mv "$WWW.new" "$WWW"
        rm -rf "$WWW.old"
        echo "   updated $WWW"
        CHANGED=1
    fi
fi

echo "== caddy"
CADDYFILE=/etc/caddy/Caddyfile
if [ -n "$ID" ]; then
    # A second relay on the host: its site block goes to sites.d/, which the
    # main Caddyfile imports (scripts/deploy-relay.sh without an id writes it).
    if ! grep -q 'import /etc/caddy/sites.d/' "$CADDYFILE" 2>/dev/null; then
        echo "   $CADDYFILE does not import /etc/caddy/sites.d/; deploy the main relay first" >&2
        exit 2
    fi
    BLOCK=/etc/caddy/sites.d/$HOST.Caddyfile
    OLD=$(mktemp -d)
    [ -f "$BLOCK" ] && cp -p "$BLOCK" "$OLD/block"
    put "$HOST.Caddyfile" "$BLOCK" 0640
    chgrp caddy "$BLOCK"
    chmod 0640 "$BLOCK"
    [ $UPDATED = 0 ] || RESTART_CADDY=1
    if ! caddy validate --adapter caddyfile --config "$CADDYFILE" >/dev/null; then
        if [ -f "$OLD/block" ]; then cp -p "$OLD/block" "$BLOCK"; else rm -f "$BLOCK"; fi
        rm -rf "$OLD"
        echo "   caddy rejected the configuration; nothing changed" >&2
        exit 2
    fi
    rm -rf "$OLD"
else
    if ! grep -q 'Managed by qxp' "$CADDYFILE" 2>/dev/null && [ -f "$CADDYFILE" ] && [ ! -f "$CADDYFILE.before-qxp" ]; then
        cp "$CADDYFILE" "$CADDYFILE.before-qxp"
        echo "   kept the previous Caddyfile as $CADDYFILE.before-qxp"
    fi
    caddy validate --adapter caddyfile --config Caddyfile >/dev/null
    put Caddyfile "$CADDYFILE" 0640
    chgrp caddy "$CADDYFILE"
    chmod 0640 "$CADDYFILE"
    [ $UPDATED = 0 ] || RESTART_CADDY=1
fi
systemctl enable -q caddy
# The admin API is off, so a new config needs a restart, not a reload.
if [ $RESTART_CADDY = 1 ]; then
    systemctl restart caddy
else
    systemctl start caddy
fi

echo "== checking"
ok=0
for _ in $(seq 1 50); do
    if [ "$(curl -s -o /dev/null -w '%{http_code}' -X OPTIONS "http://$ADDR/")" = 204 ]; then
        ok=1
        break
    fi
    sleep 0.2
done
if [ $ok = 1 ]; then echo "   relay answers"; else
    echo "   relay does not answer; see: journalctl -u $NAME" >&2
    echo "   back to the previous binary: cp $BIN.prev $BIN && systemctl restart $NAME.service" >&2
    exit 1
fi
if curl -fsS -o /dev/null --max-time 20 "https://$HOST/"; then
    echo "   https://$HOST/ serves the app"
else
    echo "   https://$HOST/ not reachable yet (certificate pending, DNS, or a provider firewall?); see: journalctl -u caddy" >&2
fi
# A certificate may still be pending: curl then fails, and the code is empty.
code=$(curl -s -o /dev/null -w '%{http_code}' --max-time 20 -X OPTIONS "https://$HOST/v0/blobs/AA") || :
if [ "$code" = 204 ]; then
    echo "   https://$HOST/v0/ reaches the relay"
else
    echo "   https://$HOST/v0/ answered $code (expected 204); see: journalctl -u caddy" >&2
fi

if [ $NEW_TOKEN = 1 ]; then
    cat <<TOK

Metrics: Prometheus may scrape https://$HOST/v0/metrics (this relay) and
https://$HOST/node-metrics (node_exporter on this host), both with
  Authorization: Bearer <token>
The token is in $METRICS_ENV on the server; it is not printed here.
TOK
fi

install -m 0644 VERSION "/usr/local/share/$NAME.version"
install -m 0644 stamp "/usr/local/share/$NAME.stamp"
if [ $CHANGED = 0 ]; then
    echo "== up to date ($(cat VERSION))"
else
    echo "== deployed $(cat VERSION)"
fi
