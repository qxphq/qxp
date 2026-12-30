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
# The first deploy asks the relay's limits, one by one: how long it keeps
# packets added with a send token and blobs (QXP_MAX_TTL, a duration like 30s,
# 1h or 7d, at most 365d; Enter keeps today's 7d), and the largest blob it
# accepts (QXP_MAX_BLOB, in bytes; Enter keeps today's 67108864). It writes
# them to /etc/qxp-relay-limits.env on the server. Later deploys reuse that
# file as it is and never ask again; edit it there and restart the relay to
# change it.
#
# Builds here, uploads, and installs only what differs from what is on the
# server, so running it again for the same version changes nothing; a new
# version replaces the binary or files and restarts only what uses them.
# The relay database is never touched. The previous binary is kept as
# /usr/local/bin/qxp-relay.prev; if the new one does not start, go back with
#   ssh -t <user>@<host> 'sudo cp /usr/local/bin/qxp-relay.prev /usr/local/bin/qxp-relay && sudo systemctl restart qxp-relay'
#
# It also hardens the host (deploy/install.sh): only <user> may log in over
# SSH, with a key; a firewall allows only SSH, HTTP and HTTPS (other rules found are
# reported, not removed); automatic
# security updates; no crash dumps; unneeded services off. Caddy comes from
# its own apt repository, pinned to the key in deploy/caddy.asc.
set -eu

usage() {
    echo "usage: $0 <host> <user>" >&2
    exit 2
}
[ $# -eq 2 ] || usage
HOST=$1
USER_AT="$2@$1"
# Where the relay listens and keeps its files; deploy/qxp-relay.service and
# deploy/install.sh name the same ones.
ADDR=127.0.0.1:8080
BIN=/usr/local/bin/qxp-relay
DB=/var/lib/qxp-relay/relay.db
WWW=/var/www/qxp

# The relay origin is https://<host>; it must be a valid origin (§2.1):
# lowercase labels of letters, digits, and inner hyphens.
echo "$HOST" | grep -Eq '^([a-z0-9]([a-z0-9-]{0,61}[a-z0-9])?\.)*[a-z0-9]([a-z0-9-]{0,61}[a-z0-9])?$' || {
    echo "invalid host: $HOST (use the lowercase DNS name)" >&2
    exit 2
}
echo "$2" | grep -Eq '^[a-z_][a-z0-9_-]*$' || {
    echo "invalid user: $2" >&2
    exit 2
}

cd "$(dirname "$0")/.."
REPO=$(pwd)

STAGE=$(mktemp -d)
# One SSH connection for all steps: the firewall limits new ones.
SSH_OPTS="-o ControlMaster=auto -o ControlPath=$STAGE.ssh -o ControlPersist=120"
# shellcheck disable=SC2064
trap "ssh $SSH_OPTS -O exit '$USER_AT' 2>/dev/null; rm -rf '$STAGE' '$STAGE.tgz'" EXIT

echo "== checking $USER_AT"
# shellcheck disable=SC2086
ARCH=$(ssh $SSH_OPTS "$USER_AT" uname -m)
[ "$ARCH" = x86_64 ] || {
    echo "the server is $ARCH; this script builds for x86_64 only" >&2
    exit 1
}
[ "$(uname -s)" = Linux ] && [ "$(uname -m)" = x86_64 ] || {
    echo "this script builds on Linux x86_64 only" >&2
    exit 1
}
LOCAL_GLIBC=$(ldd --version 2>/dev/null | head -1 | awk '{print $NF}')
SERVER_GLIBC=$(ssh $SSH_OPTS "$USER_AT" "ldd --version 2>/dev/null | head -1 | awk '{print \$NF}'" || true)
if [ -n "$LOCAL_GLIBC" ] && [ -n "$SERVER_GLIBC" ] && [ "$LOCAL_GLIBC" != "$SERVER_GLIBC" ] && [ "$(printf '%s\n%s\n' "$SERVER_GLIBC" "$LOCAL_GLIBC" | sort -V | tail -1)" = "$LOCAL_GLIBC" ]; then
    echo "the local glibc $LOCAL_GLIBC is newer than the server's $SERVER_GLIBC; build on a matching host" >&2
    exit 1
fi

# The relay's limits (§2.1): how long it keeps packets and blobs (max_ttl)
# and the largest blob it accepts (max_blob). The operator sets them once, on
# the first deploy; later deploys reuse /etc/qxp-relay-limits.env on the
# server, and install.sh never overwrites it.
LIMITS=/etc/qxp-relay-limits.env
# shellcheck disable=SC2086
if ssh $SSH_OPTS "$USER_AT" "test -f $LIMITS"; then
    echo "== reusing $LIMITS on $HOST"
else
    echo "== setting the relay's limits (written to $LIMITS on $HOST, kept by later deploys)"
    printf 'max_ttl [7d], a number and s, m, h or d, at most 365d: '
    read -r MAX_TTL || MAX_TTL=
    MAX_TTL=${MAX_TTL:-7d}
    # The same rules as the relay's parse_ttl: digits and s, m, h or d, from
    # 1 s through 365 d.
    UNIT=${MAX_TTL#"${MAX_TTL%?}"}
    NUM=${MAX_TTL%"$UNIT"}
    case $UNIT in
    s) SECS=1 ;;
    m) SECS=60 ;;
    h) SECS=3600 ;;
    d) SECS=86400 ;;
    *) SECS=0 ;;
    esac
    case $NUM in
    '' | *[!0-9]*) SECS=0 ;;
    esac
    # Leading zeros would make sh read a value as octal.
    while [ "${NUM#0}" != "$NUM" ]; do NUM=${NUM#0}; done
    [ -n "$NUM" ] && [ "${#NUM}" -le 12 ] || SECS=0
    if [ "$SECS" -gt 0 ] && [ $((NUM * SECS)) -ge 1 ] && [ $((NUM * SECS)) -le 31536000 ]; then
        :
    else
        echo "invalid duration: $MAX_TTL (a number and s, m, h or d, at most 365d: 30s, 15m, 1h, 7d)" >&2
        exit 2
    fi
    printf 'max_blob [67108864], a byte count, at least 49168 so a group picture fits: '
    read -r MAX_BLOB || MAX_BLOB=
    MAX_BLOB=${MAX_BLOB:-67108864}
    # The same rules as the relay's QXP_MAX_BLOB: plain digits, from a group
    # picture's ciphertext to the blob bound (§0.2, §5.3).
    BLOB_NUM=$MAX_BLOB
    case $BLOB_NUM in
    '' | *[!0-9]*) BLOB_NUM= ;;
    esac
    while [ "${BLOB_NUM#0}" != "$BLOB_NUM" ]; do BLOB_NUM=${BLOB_NUM#0}; done
    [ -n "$BLOB_NUM" ] && [ "${#BLOB_NUM}" -le 8 ] || BLOB_NUM=
    if [ -z "$BLOB_NUM" ] || [ "$BLOB_NUM" -lt 49168 ] || [ "$BLOB_NUM" -gt 67108864 ]; then
        echo "invalid size: $MAX_BLOB (a byte count from 49168 to 67108864)" >&2
        exit 2
    fi
    printf 'QXP_MAX_TTL=%s\nQXP_MAX_BLOB=%s\n' "$MAX_TTL" "$MAX_BLOB" > "$STAGE/qxp-relay-limits.env"
fi

echo "== building"
cargo build --locked --release -p qxp-relay
./scripts/build-wasm.sh

cp deploy/* "$STAGE/"

cp target/release/qxp-relay "$STAGE/"
# Only the files the app serves. The code and styles go under v/<hash of
# their content>/, cached for good: a cold start then asks the server only
# for index.html. A new version is a new folder, which index.html and sw.js
# point to. Imports are relative, so they stay inside the folder.
STAGE_APP="$STAGE/app"
mkdir -p "$STAGE_APP/pkg"
(cd web && cp -r style.css icon.svg src vendor "$STAGE_APP/")
cp web/pkg/qxp_wasm.js web/pkg/qxp_wasm_bg.wasm "$STAGE_APP/pkg/"
APP_HASH=$(cd "$STAGE_APP" && find . -type f | LC_ALL=C sort | xargs sha256sum | sha256sum | cut -c1-12)
mkdir -p "$STAGE/web/v"
mv "$STAGE_APP" "$STAGE/web/v/$APP_HASH"
# Compressed ahead of time, harder than Caddy would on the fly; Caddy
# serves these when the browser accepts them.
find "$STAGE/web/v" -type f \( -name '*.wasm' -o -name '*.js' -o -name '*.css' \) -exec zstd -19 -q -k {} \; -exec gzip -9 -n -k {} \;
(cd web && cp -r icon.svg manifest.webmanifest icons "$STAGE/web/")
sed -e "s#href=\"style.css\"#href=\"v/$APP_HASH/style.css\"#" -e "s#href=\"pkg/qxp_wasm_bg.wasm\"#href=\"v/$APP_HASH/pkg/qxp_wasm_bg.wasm\"#" -e "s#src=\"src/main.js\"#src=\"v/$APP_HASH/src/main.js\"#" web/index.html > "$STAGE/web/index.html"
sed -e "s#from './pkg/#from './v/$APP_HASH/pkg/#" -e "s#from './src/#from './v/$APP_HASH/src/#" web/sw.js > "$STAGE/web/sw.js"
grep -q "v/$APP_HASH/style.css" "$STAGE/web/index.html" && grep -q "v/$APP_HASH/pkg/qxp_wasm_bg.wasm" "$STAGE/web/index.html" && grep -q "v/$APP_HASH/src/main.js" "$STAGE/web/index.html" &&
    [ "$(grep -c "from './v/$APP_HASH/" "$STAGE/web/sw.js")" -eq "$(grep -c "from '\./" web/sw.js)" ] || {
    echo "could not point index.html and sw.js to v/$APP_HASH" >&2
    exit 1
}
# The GIPHY key (§5.4) from the git-ignored .env; without one, no GIFs.
GIPHY_KEY=$(sed -n 's/^GIPHY_KEY=//p' .env 2>/dev/null | tail -n 1)
[ -n "$GIPHY_KEY" ] && printf '{"giphy_key":"%s"}\n' "$GIPHY_KEY" > "$STAGE/web/config.json"
# The app version: the workspace version in Cargo.toml, the one number the
# crates, the flake and the web client all read.
VERSION=$(sed -n '/^\[workspace.package\]/,/^\[/s/^version = "\([^"]*\)"/\1/p' Cargo.toml)
[ -n "$VERSION" ] || {
    echo "no version in [workspace.package] of Cargo.toml" >&2
    exit 1
}
git -C "$REPO" diff --quiet HEAD || VERSION="$VERSION-dirty"
echo "$VERSION" > "$STAGE/VERSION"
# Shown in the web client's Settings, and compared to offer a reload after a
# deploy.
echo "$VERSION" > "$STAGE/web/version.txt"

# The CSP from index.html, as a header too, where frame-ancestors works.
CSP=$(sed -n 's/.*http-equiv="Content-Security-Policy" content="\([^"]*\)".*/\1/p' web/index.html)
[ -n "$CSP" ] || {
    echo "no CSP found in web/index.html" >&2
    exit 1
}

cat > "$STAGE/Caddyfile" <<EOF
# Managed by qxp scripts/deploy-relay.sh; changes here are overwritten.
# No access log: request paths name mailboxes.
{
	# Nothing local may reconfigure Caddy; changes need a restart.
	admin off
	persist_config off
}

$HOST {
	header {
		Strict-Transport-Security "max-age=31536000"
		X-Content-Type-Options nosniff
		Referrer-Policy no-referrer
		-Server
	}
	# Blob uploads (SPEC.md §2.4) up to 64 MiB; everything else 1 MB.
	@blob path_regexp ^/v0/mailboxes/[^/]+/blobs/[^/]+$
	@other not path_regexp ^/v0/mailboxes/[^/]+/blobs/[^/]+$
	request_body @blob {
		max_size 65MiB
	}
	request_body @other {
		max_size 1MB
	}

	handle /v0/* {
		reverse_proxy $ADDR
	}

	handle {
		root * $WWW
		encode zstd gzip
		header Content-Security-Policy "$CSP; frame-ancestors 'none'"
		# Versioned files never change; everything else is revalidated, so
		# index.html and the service worker see updates.
		@versioned path /v/*
		@unversioned not path /v/*
		header @versioned Cache-Control "public, max-age=31536000, immutable"
		header @unversioned Cache-Control no-cache
		file_server {
			precompressed zstd gzip
		}
	}
}

# Other sites on this server, each in its own file: scripts/deploy-about.sh
# writes one here. A folder that is empty or missing is only a warning.
import /etc/caddy/sites.d/*.Caddyfile
EOF

echo "== uploading"
tar -C "$STAGE" -czf "$STAGE.tgz" .
# shellcheck disable=SC2086
REMOTE=$(ssh $SSH_OPTS "$USER_AT" mktemp -d)
# shellcheck disable=SC2086
scp -q $SSH_OPTS "$STAGE.tgz" "$USER_AT:$REMOTE/bundle.tgz"

echo "== installing on $HOST"
# shellcheck disable=SC2086
ssh -t $SSH_OPTS "$USER_AT" "cd $REMOTE && tar -xzf bundle.tgz && sudo sh install.sh $HOST $2; status=\$?; rm -rf $REMOTE; exit \$status"

cat <<EOF

The first member joins with a provisioning record; everyone after that joins
with an invitation from a member:
  ssh -t $USER_AT sudo -u qxp-relay $BIN provision --db $DB --origin https://$HOST
List members, or ban one (mailbox ID from the contact's info in the app):
  ssh -t $USER_AT sudo -u qxp-relay $BIN mailboxes --db $DB
  ssh -t $USER_AT sudo -u qxp-relay $BIN ban --db $DB <mailbox-id>
EOF
