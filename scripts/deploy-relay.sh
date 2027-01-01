#!/bin/sh
# Deploys the qxp relay and the web app to an Ubuntu server (26.04 LTS,
# x86_64) over SSH:
#
#   scripts/deploy-relay.sh <host> <user> [relay-id [open-invites]]
#
# https://<host>/ then serves the web app, and https://<host>/v0/ the relay;
# the relay origin to provision is https://<host>. Caddy gets and renews the
# TLS certificate, so <host> must resolve to the server and ports 80 and 443
# must be reachable. <user> logs in with SSH and needs sudo on the server.
#
# <relay-id> runs a second relay on the same server: the binary,
# the qxp-relay user and the web app are shared, and the relay gets its own
# unit (qxp-relay-<id>), database, listening port (from 8081 up), limits and
# Caddy site block in /etc/caddy/sites.d/. Without an id the deploy is the
# server's main relay, qxp-relay. Deploy the main relay first.
#
# open-invites, with a relay id, writes QXP_OPEN_INVITES=1 into the relay's
# /etc/$NAME.env, so its front page hands out invites to anyone; they count
# against its hourly new-mailbox limit. Without it the env file has no
# QXP_OPEN_INVITES, on a re-deploy too: the arguments say what a relay is.
#
# The first deploy of a relay asks its limits, one by one: how long it keeps
# packets added with a send token and blobs (QXP_MAX_TTL, a duration like 30s,
# 1h or 7d, at most 365d; Enter keeps today's 7d), the largest blob it accepts
# (QXP_MAX_BLOB, in bytes; Enter keeps today's 67108864), and its rate limits
# (QXP_NEW_USERS_PER_HOUR, new mailboxes an hour, Enter keeps 5; and
# QXP_MSGS_PER_MINUTE, packets a minute from one send token, Enter keeps 60; 0
# turns either off). It writes them to /etc/qxp-relay-limits.env on the
# server, or the relay's own /etc/qxp-relay-<id>-limits.env. Later deploys
# reuse that file as it is and never ask again; edit it there and restart the
# relay to change it.
#
# Builds here, uploads, and installs only what differs from what is on the
# server. When the server already has this tree (its content stamp, a hash
# of the sources the relay and the web app are built from, which leaves the
# app version out) and the relay's open-invites argument matches, the deploy
# changes nothing, so it is skipped before the build, the limits questions
# and the host hardening: remove /usr/local/share/$NAME.stamp on the server
# to force a full run. A dirty tree (VERSION-dirty) is never skipped. New
# files replace the binary or files and restart only what uses them.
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
    echo "usage: $0 <host> <user> [relay-id [open-invites]]" >&2
    exit 2
}
[ $# -ge 2 ] && [ $# -le 4 ] || usage
HOST=$1
USER_AT="$2@$1"
ID=${3:-}
OPEN=${4:-}
# Where the relay listens and keeps its files, as deploy/install.sh and the
# generated unit name them. One relay per id; the binary and the web root
# are shared, the database, environment, limits and unit are per relay.
NAME=qxp-relay${ID:+-$ID}
BIN=/usr/local/bin/qxp-relay
DB=/var/lib/$NAME/relay.db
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
case $OPEN in
'') ;;
open-invites) [ -n "$ID" ] || { echo "open-invites needs a relay id" >&2; exit 2; } ;;
*) echo "invalid option: $OPEN (only open-invites)" >&2; exit 2 ;;
esac
[ -z "$ID" ] || echo "$ID" | grep -Eq '^[a-z][a-z0-9-]{0,15}$' || {
    echo "invalid relay id: $ID (lowercase letters, digits and inner hyphens, up to 16, starting with a letter)" >&2
    exit 2
}

cd "$(dirname "$0")/.."
REPO=$(pwd)

# The app version: the workspace version in Cargo.toml, the one number the
# crates, the flake and the web client all read. An uncommitted change, new
# or modified, makes it -dirty: that build is nobody else's.
VERSION=$(sed -n '/^\[workspace.package\]/,/^\[/s/^version = "\([^"]*\)"/\1/p' Cargo.toml)
[ -n "$VERSION" ] || {
    echo "no version in [workspace.package] of Cargo.toml" >&2
    exit 1
}
case $(git -C "$REPO" status --porcelain) in
'') ;;
*) VERSION="$VERSION-dirty" ;;
esac

# The deploy stamp: the files the server runs and serves, by their content —
# the relay and wasm crates, the web app, the deploy scripts and the
# dependency lock. The app version is left out, with the version lines of
# Cargo.toml and of the workspace crates in Cargo.lock blanked: a bare
# version bump ships nothing, so it must not deploy.
STAMP=$(
    {
        sed 's/^version = "[^"]*"$/version = ""/' Cargo.toml
        awk '/^name = "qxp/{q=1} /^version = /{if(q){print "version = \"\"";q=0;next}} {print}' Cargo.lock
        git ls-files -z -- crates/qxp-relay crates/qxp-protocol crates/qxp-client-core \
            crates/qxp-wasm web deploy scripts/build-wasm.sh scripts/deploy-relay.sh | xargs -0 sha256sum
    } | sha256sum | cut -c1-12
)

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

# What the server has of this relay now: the version and the content stamp
# install.sh recorded, and whether it hands out invites (- when the relay is
# not there). The same stamp and the same open-invites argument: this deploy
# would change nothing, so it does not run. A -dirty tree never skips.
# shellcheck disable=SC2086
STATE=$(ssh $SSH_OPTS "$USER_AT" sh -s -- "$NAME" <<'PROBE'
v=-
[ -f "/usr/local/share/$1.version" ] && v=$(cat "/usr/local/share/$1.version")
s=-
[ -f "/usr/local/share/$1.stamp" ] && s=$(cat "/usr/local/share/$1.stamp")
o=-
if [ -f "/etc/$1.env" ]; then
    o=0
    grep -q '^QXP_OPEN_INVITES=1$' "/etc/$1.env" && o=1
fi
printf '%s %s %s\n' "$v" "$s" "$o"
PROBE
)
SERVER_VERSION=${STATE%% *}
SERVER_OPEN=${STATE##* }
SERVER_STAMP=$(printf '%s\n' "$STATE" | cut -d' ' -f2)
OPEN_BIT=$([ -n "$OPEN" ] && echo 1 || echo 0)
if [ "$STAMP" = "$SERVER_STAMP" ] && [ "${VERSION%-dirty}" = "$VERSION" ] && [ "$OPEN_BIT" = "$SERVER_OPEN" ]; then
    echo "== $NAME on $HOST already serves this tree ($SERVER_VERSION); nothing to deploy"
    exit 0
fi

# Where the relay listens. The main relay is 127.0.0.1:8080. A relay with an
# id keeps the address its unit already names; a new one takes the lowest
# port from 8081 up that no relay unit names and nothing listens on.
if [ -z "$ID" ]; then
    ADDR=127.0.0.1:8080
else
    # shellcheck disable=SC2086
    ADDR=$(ssh $SSH_OPTS "$USER_AT" sh -s -- "$NAME" <<'PROBE'
unit=/etc/systemd/system/$1.service
if [ -f "$unit" ]; then
    sed -n 's/.*--listen \([^ ]*\).*/\1/p' "$unit" | head -n 1
    exit 0
fi
for p in $(seq 8081 8180); do
    grep -qsE -- "--listen 127\.0\.0\.1:$p\$" /etc/systemd/system/*.service && continue
    ss -ltnH "sport = :$p" 2>/dev/null | grep -q . && continue
    echo "127.0.0.1:$p"
    exit 0
done
exit 1
PROBE
) || ADDR=
    [ -n "$ADDR" ] || {
        echo "could not pick a port for $NAME: no free one in 8081-8180" >&2
        exit 1
    }
    # The relay's Caddy site block is imported by the main relay's Caddyfile,
    # so refuse before the build if that one is not there.
    # shellcheck disable=SC2086
    ssh $SSH_OPTS "$USER_AT" "grep -q 'import /etc/caddy/sites.d/' /etc/caddy/Caddyfile" || {
        echo "deploy the main relay first: /etc/caddy/Caddyfile on $HOST does not import /etc/caddy/sites.d/" >&2
        exit 1
    }
fi

# A whole number as the relay reads it: plain digits, 0 through 4294967295
# (u32::MAX), leading zeros stripped. Prints nothing if it is not one.
count_of() {
    case $1 in
    '' | *[!0-9]*) return 0 ;;
    esac
    n=$1
    while [ "${n#0}" != "$n" ]; do n=${n#0}; done
    n=${n:-0}
    [ "${#n}" -le 10 ] || return 0
    [ "$n" -le 4294967295 ] || return 0
    printf '%s' "$n"
}

# The relay's limits (§2.1, §2.3): how long it keeps packets and blobs
# (max_ttl), the largest blob it accepts (max_blob), and its rate limits
# (new mailboxes and packets per send token, an hour each). The operator sets
# them once, on the relay's first deploy; later deploys reuse its file on the
# server, and install.sh never overwrites it.
LIMITS=/etc/$NAME-limits.env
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
    printf 'new mailboxes per hour [5], 0 turns it off: '
    read -r NEW_USERS || NEW_USERS=
    NEW_USERS=${NEW_USERS:-5}
    NEW_USERS=$(count_of "$NEW_USERS") || NEW_USERS=
    if [ -z "$NEW_USERS" ]; then
        echo "invalid count: a whole number from 0 to 4294967295 (0 turns it off)" >&2
        exit 2
    fi
    printf 'packets per minute from one send token [60], 0 turns it off: '
    read -r MSGS_MINUTE || MSGS_MINUTE=
    MSGS_MINUTE=${MSGS_MINUTE:-60}
    MSGS_MINUTE=$(count_of "$MSGS_MINUTE") || MSGS_MINUTE=
    if [ -z "$MSGS_MINUTE" ]; then
        echo "invalid count: a whole number from 0 to 4294967295 (0 turns it off)" >&2
        exit 2
    fi
    printf 'QXP_MAX_TTL=%s\nQXP_MAX_BLOB=%s\nQXP_NEW_USERS_PER_HOUR=%s\nQXP_MSGS_PER_MINUTE=%s\n' \
        "$MAX_TTL" "$MAX_BLOB" "$NEW_USERS" "$MSGS_MINUTE" > "$STAGE/$NAME-limits.env"
fi

echo "== building"
cargo build --locked --release -p qxp-relay
./scripts/build-wasm.sh

cp deploy/* "$STAGE/"

cp target/release/qxp-relay "$STAGE/"
# The unit is deploy/qxp-relay.service with this relay's own name, paths and
# listen address: the same file for the main relay, which changes nothing.
rm -f "$STAGE/qxp-relay.service"
sed -e "s#/etc/qxp-relay\.env#/etc/$NAME.env#" \
    -e "s#/etc/qxp-relay-limits\.env#/etc/$NAME-limits.env#" \
    -e "s#^ExecStart=.*#ExecStart=$BIN serve --db $DB --listen $ADDR#" \
    -e "s#^StateDirectory=.*#StateDirectory=$NAME#" \
    -e "s#^Description=.*#Description=qxp relay${ID:+ ($ID)}#" \
    deploy/qxp-relay.service > "$STAGE/$NAME.service"
grep -q "serve --db $DB --listen $ADDR" "$STAGE/$NAME.service" || {
    echo "could not write the unit for $NAME" >&2
    exit 1
}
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
# The app version: the workspace version in Cargo.toml, read above.
echo "$VERSION" > "$STAGE/VERSION"
# What this bundle was built from; the next deploy reads it to skip.
echo "$STAMP" > "$STAGE/stamp"
# Shown in the web client's Settings, and compared to offer a reload after a
# deploy.
echo "$VERSION" > "$STAGE/web/version.txt"

# The CSP from index.html, as a header too, where frame-ancestors works.
CSP=$(sed -n 's/.*http-equiv="Content-Security-Policy" content="\([^"]*\)".*/\1/p' web/index.html)
[ -n "$CSP" ] || {
    echo "no CSP found in web/index.html" >&2
    exit 1
}

# The site block: the relay under /v0/ and the web app. Every relay gets the
# same one; the first one's Caddyfile adds the global options and the
# sites.d import, a later relay writes its block to sites.d/ as
# scripts/deploy-about.sh does.
cat > "$STAGE/site.Caddyfile" <<EOF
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

	# Operator metrics, Prometheus text: the relay's at /v0/metrics,
	# node_exporter's (loopback 9100) at /node-metrics. A bearer token set
	# by install.sh from /etc/qxp-relay-metrics.env gates them; 401 without.
	@metrics path /v0/metrics /node-metrics
	@noauth not header Authorization "Bearer __QXP_METRICS_TOKEN__"
	handle @metrics {
		# handle blocks run in the order written, so the 401 comes first:
		# respond is ordered after handle by Caddy itself.
		handle @noauth {
			header WWW-Authenticate Bearer
			respond "unauthorized" 401
		}
		handle /node-metrics {
			rewrite * /metrics
			reverse_proxy 127.0.0.1:9100
		}
		handle {
			reverse_proxy $ADDR
		}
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
EOF
if [ -n "$ID" ]; then
    mv "$STAGE/site.Caddyfile" "$STAGE/$HOST.Caddyfile"
else
    {
        cat <<'EOF'
# Managed by qxp scripts/deploy-relay.sh; changes here are overwritten.
# No access log: request paths name mailboxes.
{
	# Nothing local may reconfigure Caddy; changes need a restart.
	admin off
	persist_config off
}

EOF
        cat "$STAGE/site.Caddyfile"
        cat <<'EOF'

# Other sites on this server, each in its own file: scripts/deploy-about.sh
# and a relay deployed with a relay id write one here. A folder that is empty
# or missing is only a warning.
import /etc/caddy/sites.d/*.Caddyfile
EOF
    } > "$STAGE/Caddyfile"
    rm -f "$STAGE/site.Caddyfile"
fi

echo "== uploading"
tar -C "$STAGE" -czf "$STAGE.tgz" .
# shellcheck disable=SC2086
REMOTE=$(ssh $SSH_OPTS "$USER_AT" mktemp -d)
# shellcheck disable=SC2086
scp -q $SSH_OPTS "$STAGE.tgz" "$USER_AT:$REMOTE/bundle.tgz"

echo "== installing on $HOST"
# shellcheck disable=SC2086
ssh -t $SSH_OPTS "$USER_AT" "cd $REMOTE && tar -xzf bundle.tgz && sudo sh install.sh $HOST $2 $ID $OPEN; status=\$?; rm -rf $REMOTE; exit \$status"

# The metrics gate lives in each relay's Caddy site block, but /v0/metrics in
# the shared binary. Another relay on this host keeps its older block until
# it is deployed again: its metrics answer without the token until then.
# shellcheck disable=SC2086
OTHERS=$(ssh $SSH_OPTS "$USER_AT" "ls /etc/systemd/system/qxp-relay*.service 2>/dev/null | xargs -n1 basename" || true)
for u in $OTHERS; do
    [ "$u" = "$NAME.service" ] && continue
    echo "note: $u was not redeployed; deploy it too so its /v0/metrics is gated" >&2
done

if [ -n "$OPEN" ]; then
    cat <<EOF

This relay (https://$HOST/) hands out invites on its front page: scan the
code or continue in the browser. Its hourly new-mailbox limit caps how many
can join meanwhile (QXP_NEW_USERS_PER_HOUR in /etc/$NAME-limits.env).
List members, or ban one (mailbox ID from the contact's info in the app):
  ssh -t $USER_AT sudo -u qxp-relay $BIN mailboxes --db $DB
  ssh -t $USER_AT sudo -u qxp-relay $BIN ban --db $DB <mailbox-id>
EOF
elif [ -n "$ID" ]; then
    cat <<EOF

Members join with an invitation from a member, or with a provisioning record
from the operator:
  ssh -t $USER_AT sudo -u qxp-relay $BIN provision --db $DB --origin https://$HOST
List members, or ban one:
  ssh -t $USER_AT sudo -u qxp-relay $BIN mailboxes --db $DB
  ssh -t $USER_AT sudo -u qxp-relay $BIN ban --db $DB <mailbox-id>
EOF
else
    cat <<EOF

The first member joins with a provisioning record; everyone after that joins
with an invitation from a member:
  ssh -t $USER_AT sudo -u qxp-relay $BIN provision --db $DB --origin https://$HOST
List members, or ban one (mailbox ID from the contact's info in the app):
  ssh -t $USER_AT sudo -u qxp-relay $BIN mailboxes --db $DB
  ssh -t $USER_AT sudo -u qxp-relay $BIN ban --db $DB <mailbox-id>
EOF
fi
