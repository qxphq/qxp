#!/bin/sh
# Deploys the qxp relay and the web app to an Ubuntu server (26.04 LTS,
# x86_64) over SSH:
#
#   scripts/deploy-relay.sh <host> <user>
#
# https://<host>/ then serves the web app, and https://<host>/v0/ the relay;
# the relay origin to provision is https://<host>. Caddy gets and renews the
# TLS certificate, so <host> must resolve to the server and ports 80 and 443
# must be reachable. <user> logs in with SSH and needs sudo on the server.
#
# Builds here, uploads, and installs only what differs from what is on the
# server, so running it again for the same version changes nothing; a new
# version replaces the binary or files and restarts only what uses them.
# The relay database is never touched. The previous binary is kept as
# /usr/local/bin/qxp-relay.prev.
set -eu

usage() {
    echo "usage: $0 <host> <user>" >&2
    exit 2
}
[ $# -eq 2 ] || usage
HOST=$1
USER_AT="$2@$1"

# The relay origin is https://<host>; it must be a valid origin (§2.1):
# lowercase labels of letters, digits, and inner hyphens.
echo "$HOST" | grep -Eq '^([a-z0-9]([a-z0-9-]{0,61}[a-z0-9])?\.)*[a-z0-9]([a-z0-9-]{0,61}[a-z0-9])?$' || {
    echo "invalid host: $HOST (use the lowercase DNS name)" >&2
    exit 2
}

cd "$(dirname "$0")/.."
REPO=$(pwd)

echo "== checking $USER_AT"
ARCH=$(ssh "$USER_AT" uname -m)
[ "$ARCH" = x86_64 ] || {
    echo "the server is $ARCH; this script builds for x86_64 only" >&2
    exit 1
}

echo "== building"
cargo build --release -p qxp-relay
./scripts/build-wasm.sh

STAGE=$(mktemp -d)
trap 'rm -rf "$STAGE"' EXIT
mkdir -p "$STAGE/web/pkg"
cp target/release/qxp-relay "$STAGE/"
# Only the files the app serves (see web/sw.js).
(cd web && cp -r index.html style.css icon.svg manifest.webmanifest sw.js icons src "$STAGE/web/")
cp web/pkg/qxp_wasm.js web/pkg/qxp_wasm_bg.wasm "$STAGE/web/pkg/"
VERSION=$(git -C "$REPO" describe --always --dirty)
echo "$VERSION" > "$STAGE/VERSION"

# The CSP from index.html, as a header too, where frame-ancestors works.
CSP=$(sed -n 's/.*http-equiv="Content-Security-Policy" content="\([^"]*\)".*/\1/p' web/index.html)
[ -n "$CSP" ] || {
    echo "no CSP found in web/index.html" >&2
    exit 1
}

cat > "$STAGE/qxp-relay.service" <<EOF
[Unit]
Description=qxp relay
After=network.target

[Service]
User=qxp-relay
Group=qxp-relay
ExecStart=/usr/local/bin/qxp-relay serve --db /var/lib/qxp-relay/relay.db --listen 127.0.0.1:8080
Restart=on-failure
StateDirectory=qxp-relay
StateDirectoryMode=0700
NoNewPrivileges=yes
ProtectSystem=strict
ProtectHome=yes
PrivateTmp=yes
PrivateDevices=yes
ProtectKernelTunables=yes
ProtectKernelModules=yes
ProtectControlGroups=yes
RestrictAddressFamilies=AF_INET AF_INET6 AF_UNIX
RestrictNamespaces=yes
LockPersonality=yes
MemoryDenyWriteExecute=yes
SystemCallArchitectures=native
CapabilityBoundingSet=

[Install]
WantedBy=multi-user.target
EOF

cat > "$STAGE/Caddyfile" <<EOF
# Managed by qxp scripts/deploy-relay.sh; changes here are overwritten.
$HOST {
	header Strict-Transport-Security "max-age=31536000"
	header X-Content-Type-Options nosniff
	header Referrer-Policy no-referrer

	handle /v0/* {
		reverse_proxy 127.0.0.1:8080
	}

	handle {
		root * /var/www/qxp
		encode zstd gzip
		header Content-Security-Policy "$CSP; frame-ancestors 'none'"
		# Revalidate every file, so the service worker sees updates.
		header Cache-Control no-cache
		file_server
	}
}
EOF

cat > "$STAGE/install.sh" <<'EOF'
#!/bin/sh
# Runs on the server as root, in the unpacked bundle.
set -eu
HOST=$1
CHANGED_RELAY=0
CHANGED_CADDY=0
CHANGED_WEB=0

# Copies $1 to $2 with mode $3 if the contents differ; returns 0 if it did.
put() {
    if [ -f "$2" ] && cmp -s "$1" "$2"; then
        return 1
    fi
    install -m "$3" "$1" "$2.new"
    mv -f "$2.new" "$2"
    echo "   updated $2"
}

if ! command -v caddy >/dev/null; then
    echo "== installing caddy"
    apt-get update -q
    DEBIAN_FRONTEND=noninteractive apt-get install -y -q caddy
fi

if ! id qxp-relay >/dev/null 2>&1; then
    echo "== creating user qxp-relay"
    useradd --system --home-dir /var/lib/qxp-relay --no-create-home --shell /usr/sbin/nologin qxp-relay
fi

echo "== relay"
if [ -f /usr/local/bin/qxp-relay ] && ! cmp -s qxp-relay /usr/local/bin/qxp-relay; then
    cp -f /usr/local/bin/qxp-relay /usr/local/bin/qxp-relay.prev
fi
put qxp-relay /usr/local/bin/qxp-relay 0755 && CHANGED_RELAY=1
put qxp-relay.service /etc/systemd/system/qxp-relay.service 0644 && CHANGED_RELAY=1
if [ $CHANGED_RELAY = 1 ]; then
    systemctl daemon-reload
    systemctl enable -q qxp-relay
    systemctl restart qxp-relay
else
    systemctl enable -q --now qxp-relay
fi

echo "== web app"
if [ -d /var/www/qxp ] && diff -rq web /var/www/qxp >/dev/null 2>&1; then
    :
else
    mkdir -p /var/www
    rm -rf /var/www/qxp.new
    cp -r web /var/www/qxp.new
    chmod -R u=rwX,go=rX /var/www/qxp.new
    rm -rf /var/www/qxp.old
    [ -d /var/www/qxp ] && mv /var/www/qxp /var/www/qxp.old
    mv /var/www/qxp.new /var/www/qxp
    rm -rf /var/www/qxp.old
    CHANGED_WEB=1
    echo "   updated /var/www/qxp"
fi

echo "== caddy"
if [ -f /etc/caddy/Caddyfile ] && ! grep -q 'Managed by qxp' /etc/caddy/Caddyfile && [ ! -f /etc/caddy/Caddyfile.before-qxp ]; then
    cp /etc/caddy/Caddyfile /etc/caddy/Caddyfile.before-qxp
    echo "   kept the previous Caddyfile as /etc/caddy/Caddyfile.before-qxp"
fi
caddy validate --adapter caddyfile --config Caddyfile >/dev/null
put Caddyfile /etc/caddy/Caddyfile 0644 && CHANGED_CADDY=1
if [ $CHANGED_CADDY = 1 ]; then
    systemctl enable -q caddy
    systemctl reload-or-restart caddy
else
    systemctl enable -q --now caddy
fi

if command -v ufw >/dev/null && ufw status | grep -q 'Status: active'; then
    for port in 80/tcp 443/tcp; do
        ufw status | grep -q "^$port .*ALLOW" || { ufw allow "$port" >/dev/null && echo "   ufw: allowed $port"; }
    done
fi

echo "== checking"
ok=0
for _ in $(seq 1 50); do
    if [ "$(curl -s -o /dev/null -w '%{http_code}' -X OPTIONS http://127.0.0.1:8080/)" = 204 ]; then
        ok=1
        break
    fi
    sleep 0.2
done
if [ $ok = 1 ]; then echo "   relay answers"; else
    echo "   relay does not answer; see: journalctl -u qxp-relay" >&2
    exit 1
fi
if curl -fsS -o /dev/null --max-time 20 "https://$HOST/"; then
    echo "   https://$HOST/ serves the app"
else
    echo "   https://$HOST/ not reachable yet (certificate pending, DNS, or firewall?); see: journalctl -u caddy" >&2
fi

install -m 0644 VERSION /usr/local/share/qxp-relay.version 2>/dev/null || {
    mkdir -p /usr/local/share && install -m 0644 VERSION /usr/local/share/qxp-relay.version
}
if [ $CHANGED_RELAY = 0 ] && [ $CHANGED_WEB = 0 ] && [ $CHANGED_CADDY = 0 ]; then
    echo "== up to date ($(cat VERSION))"
else
    echo "== deployed $(cat VERSION)"
fi
EOF

echo "== uploading"
tar -C "$STAGE" -czf "$STAGE.tgz" .
REMOTE=$(ssh "$USER_AT" mktemp -d)
scp -q "$STAGE.tgz" "$USER_AT:$REMOTE/bundle.tgz"
rm -f "$STAGE.tgz"

echo "== installing on $HOST"
ssh -t "$USER_AT" "cd $REMOTE && tar -xzf bundle.tgz && sudo sh install.sh $HOST; status=\$?; rm -rf $REMOTE; exit \$status"

cat <<EOF

Create a provisioning record (one per new profile):
  ssh -t $USER_AT sudo -u qxp-relay /usr/local/bin/qxp-relay provision --db /var/lib/qxp-relay/relay.db --origin https://$HOST
EOF
