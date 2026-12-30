#!/bin/sh
# Deploys the qxp project page — the static site/ folder — to a server, as
# https://about.qxp.chat/:
#
#   scripts/deploy-about.sh <host> <user>
#
# The site stands alone: it explains the protocol and how to install the app,
# and it needs no relay, no database and no build. <host> is any server you
# control; about.qxp.chat must resolve to it, so Caddy can get a certificate.
# The files go to /var/www/qxp-about and the site block to
# /etc/caddy/sites.d/about.qxp.chat.Caddyfile, which the main Caddyfile
# imports. A relay deployed by scripts/deploy-relay.sh shares that Caddy and
# its certificate and keeps its own Caddyfile. A server without one gets the
# qxp Caddyfile: the package's default and any other unmanaged file is kept
# as /etc/caddy/Caddyfile.before-qxp-about, as deploy-relay.sh does.
#
# It uploads and installs only what differs. When the server already serves
# these exact files and this exact site block, the deploy would change
# nothing, so it is skipped before the upload: delete the block file
# /etc/caddy/sites.d/about.qxp.chat.Caddyfile on the server to force a full
# run. Nothing here touches the relay or its database.
set -eu

usage() {
    echo "usage: $0 <host> <user>" >&2
    exit 2
}
[ $# -eq 2 ] || usage
HOST=$1
USER_AT="$2@$1"
# The domain of this site, and where the server keeps it.
NAME=about.qxp.chat
WWW=/var/www/qxp-about
SITES=/etc/caddy/sites.d

# As in deploy-relay.sh: no option-like argument reaches ssh or scp.
echo "$HOST" | grep -Eq '^([a-z0-9]([a-z0-9-]{0,61}[a-z0-9])?\.)*[a-z0-9]([a-z0-9-]{0,61}[a-z0-9])?$' || {
    echo "invalid host: $HOST (use the lowercase DNS name)" >&2
    exit 2
}
echo "$2" | grep -Eq '^[a-z_][a-z0-9_-]*$' || {
    echo "invalid user: $2" >&2
    exit 2
}

cd "$(dirname "$0")/.."
[ -f site/index.html ] && [ -f site/styles.css ] || {
    echo "site/index.html and site/styles.css are missing" >&2
    exit 1
}

echo "== staging"
STAGE=$(mktemp -d)
# One SSH connection for all steps: the firewall limits new ones (ufw limit
# 22/tcp, 6 in 30 s), as deploy-relay.sh notes.
SSH_OPTS="-o ControlMaster=auto -o ControlPath=$STAGE.ssh -o ControlPersist=120"
REMOTE_DIR=
trap 'ssh $SSH_OPTS -O exit "$USER_AT" 2>/dev/null; rm -rf "$STAGE" "$STAGE.tgz"' EXIT

echo "== checking $USER_AT"
# shellcheck disable=SC2086
ssh $SSH_OPTS "$USER_AT" "command -v caddy >/dev/null || { echo 'caddy is not installed' >&2; exit 1; }" || {
    echo "install caddy on the server first (scripts/deploy-relay.sh does)" >&2
    exit 1
}

mkdir -p "$STAGE/site"
cp -r site/. "$STAGE/site/"
# Only what the site is: its own notes stay out of the public folder.
rm -f "$STAGE/site/README.md"

# The Caddy site block; the install checks it before replacing the one on the
# server, so a bad file here never gets that far.
cat > "$STAGE/$NAME.Caddyfile" <<EOF
# Managed by qxp scripts/deploy-about.sh.
$NAME {
	header {
		Strict-Transport-Security "max-age=31536000"
		X-Content-Type-Options nosniff
		Referrer-Policy no-referrer
		Content-Security-Policy "default-src 'none'; script-src 'none'; style-src 'self' https://fonts.googleapis.com; font-src https://fonts.gstatic.com; img-src 'self'; base-uri 'none'; form-action 'none'"
		-Server
	}
	encode zstd gzip
	root * $WWW
	file_server
}
EOF

# One hash over a folder's files: their paths and their contents, in path
# order. The same tree gives the same hash here and on the server.
tree_hash() {
    (cd "$1" && find . -type f -exec sha256sum {} + | LC_ALL=C sort -k2 | sha256sum | cut -c1-64)
}

# What the server serves now: the hash of the files, the hash of its site
# block, and 1 when its Caddyfile is one qxp wrote that imports sites.d.
# shellcheck disable=SC2086
STATE=$(ssh $SSH_OPTS "$USER_AT" sh -s -- "$WWW" "$SITES/$NAME.Caddyfile" /etc/caddy/Caddyfile "$SITES" <<'PROBE'
h=-
[ -d "$1" ] && h=$(cd "$1" && find . -type f -exec sha256sum {} + | LC_ALL=C sort -k2 | sha256sum | cut -c1-64)
b=-
[ -f "$2" ] && b=$(sha256sum < "$2" | cut -c1-64)
c=0
grep -q 'Managed by qxp' "$3" 2>/dev/null && grep -q "import $4/" "$3" && c=1
printf '%s %s %s\n' "$h" "$b" "$c"
PROBE
)
if [ "$STATE" = "$(tree_hash "$STAGE/site") $(sha256sum < "$STAGE/$NAME.Caddyfile" | cut -c1-64) 1" ]; then
    echo "== $NAME on $HOST serves these files already; nothing to deploy"
    exit 0
fi

# Runs on the server as root, in the bundle uploaded below.
cat > "$STAGE/install.sh" <<'REMOTE'
set -eu
NAME=$1
WWW=$2
SITES=$3
CHANGED=0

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

echo "== files"
if ! { [ -d "$WWW" ] && diff -rq site "$WWW" >/dev/null 2>&1; }; then
    mkdir -p "$(dirname "$WWW")"
    rm -rf "$WWW.new" "$WWW.old"
    cp -r site "$WWW.new"
    chmod -R u=rwX,go=rX "$WWW.new"
    [ -d "$WWW" ] && mv "$WWW" "$WWW.old"
    mv "$WWW.new" "$WWW"
    rm -rf "$WWW.old"
    echo "   updated $WWW"
    CHANGED=1
fi

echo "== caddy"
CADDY=/etc/caddy/Caddyfile
BLOCKFILE="$SITES/$NAME.Caddyfile"
mkdir -p "$SITES"

# Staged and validated before it counts, as deploy/install.sh does: a bad
# config here would break the relay's site too at its next restart. On a
# failed validation the previous files go back.
OLD=$(mktemp -d)
[ -f "$CADDY" ] && cp -p "$CADDY" "$OLD/Caddyfile"
[ -f "$BLOCKFILE" ] && cp -p "$BLOCKFILE" "$OLD/block"
rollback() {
    if [ -f "$OLD/Caddyfile" ]; then cp -p "$OLD/Caddyfile" "$CADDY"; else rm -f "$CADDY"; fi
    if [ -f "$OLD/block" ]; then cp -p "$OLD/block" "$BLOCKFILE"; else rm -f "$BLOCKFILE"; fi
    rm -rf "$OLD"
}
CHANGED_BEFORE=$CHANGED

put "$NAME.Caddyfile" "$BLOCKFILE" 0644

if [ ! -f "$CADDY" ] || ! grep -q 'Managed by qxp' "$CADDY"; then
    # No Caddyfile yet, or one qxp did not write (the package's default, with
    # its /usr/share/caddy site on :80): keep it and write the qxp one, as
    # deploy-relay.sh does.
    if [ -f "$CADDY" ] && [ ! -f "$CADDY.before-qxp-about" ]; then
        cp "$CADDY" "$CADDY.before-qxp-about"
        echo "   kept the previous Caddyfile as $CADDY.before-qxp-about"
    fi
    cat > "$CADDY" <<EOF
# Managed by qxp scripts/deploy-about.sh; changes here are overwritten.
{
	admin off
	persist_config off
}

import $SITES/*.Caddyfile
EOF
    echo "   wrote $CADDY"
    CHANGED=1
elif ! grep -q "import $SITES/" "$CADDY"; then
    # A relay Caddyfile from before the import line: add it, so the site is
    # served again. The relay's own configuration is kept.
    if [ ! -f "$CADDY.before-qxp-about" ]; then
        cp "$CADDY" "$CADDY.before-qxp-about"
        echo "   kept the previous Caddyfile as $CADDY.before-qxp-about"
    fi
    printf '\n# Other sites on this server, each in its own file.\nimport %s/*.Caddyfile\n' "$SITES" >> "$CADDY"
    echo "   added the import line to $CADDY"
    CHANGED=1
fi

# An import glob that matches nothing is a warning, so an empty folder is fine.
if ! caddy validate --adapter caddyfile --config "$CADDY" >/dev/null; then
    echo "   caddy rejected the configuration; nothing changed" >&2
    rollback
    CHANGED=$CHANGED_BEFORE
    exit 1
fi
rm -rf "$OLD"
systemctl enable -q caddy
# The admin API is off, so a new config needs a restart, not a reload.
if [ $CHANGED = 1 ]; then
    systemctl restart caddy
else
    systemctl start caddy
fi

echo "== checking"
# A certificate may still be pending: curl then fails, and the code is empty.
code=$(curl -s -o /dev/null -w '%{http_code}' --max-time 20 "https://$NAME/") || :
if [ "$code" = 200 ]; then
    echo "   https://$NAME/ serves the site"
else
    echo "   https://$NAME/ answered $code (certificate pending, DNS, or a provider firewall?); see: journalctl -u caddy" >&2
fi
if [ $CHANGED = 0 ]; then
    echo "== up to date"
else
    echo "== deployed"
fi
REMOTE
# shellcheck disable=SC2086
REMOTE_DIR=$(ssh $SSH_OPTS "$USER_AT" mktemp -d)

echo "== uploading"
tar -C "$STAGE" -czf "$STAGE.tgz" .
# shellcheck disable=SC2086
scp -q $SSH_OPTS "$STAGE.tgz" "$USER_AT:$REMOTE_DIR/bundle.tgz"

echo "== installing"
# shellcheck disable=SC2086
ssh -t $SSH_OPTS "$USER_AT" "cd $REMOTE_DIR && tar -xzf bundle.tgz && sudo sh install.sh $NAME $WWW $SITES; status=\$?; rm -rf $REMOTE_DIR; exit \$status"