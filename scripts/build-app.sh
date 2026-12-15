#!/bin/sh
# Builds the desktop app's downloads (the app, and the qxp CLI), served at https://<host>/app/ by
# scripts/deploy-relay.sh:
#
#   scripts/build-app.sh stamp                 the fingerprint of what goes into the app
#   scripts/build-app.sh build <host> <dir>    the downloads, into <dir>
#
# <dir> gets, x86_64 only:
#   qxp-app-x86_64.pkg.tar.zst  Arch: sudo pacman -U https://<host>/app/qxp-app-x86_64.pkg.tar.zst
#   nix.tar.gz                  Nix: nix profile add https://<host>/app/nix.tar.gz
#   qxp-app-nix.tar.gz          the Nix-built binaries that flake fetches
#   stamp                       the fingerprint they were built from
#
# The deploy rebuilds only when the fingerprint differs from the server's:
# the web client is not in the app, which loads it from the site.
# Needs Nix and Podman.
set -eu
cd "$(dirname "$0")/.."

# The app's and the CLI's files and those of the workspace crates the CLI is
# built from (not READMEs or tests), the Nix inputs, the icons (the splash
# shows icon.svg), this script, and the versions of the crates they are
# built from (not of the rest of the workspace).
stamp() {
    {
        find crates/qxp-app crates/qxp-cli/src crates/qxp-cli/Cargo.toml crates/qxp-protocol/src crates/qxp-protocol/Cargo.toml \
            crates/qxp-client-core/src crates/qxp-client-core/Cargo.toml -type f ! -path 'crates/qxp-app/gen/*' ! -name '*.md' | LC_ALL=C sort | xargs sha256sum
        sha256sum flake.nix flake.lock web/icon.svg web/icons/icon-512.png scripts/build-app.sh
        cargo tree --locked --offline -p qxp-app -p qxp-cli -e normal,build --prefix none --target all | sed 's/ (.*//' | LC_ALL=C sort -u
    } | sha256sum | cut -c1-12
}

case "${1:-}" in
stamp)
    stamp
    exit 0
    ;;
build) [ $# -eq 3 ] || { echo "usage: $0 build <host> <dir>" >&2; exit 2; } ;;
*)
    echo "usage: $0 stamp | build <host> <dir>" >&2
    exit 2
    ;;
esac
HOST=$2
mkdir -p "$3"
OUT=$(realpath "$3")
STAMP=$(stamp)
TMP=$(mktemp -d)
trap 'rm -rf "$TMP"' EXIT

echo "   nix build"
BUILT=$(nix build --no-link --print-out-paths .#default)
mkdir -p "$TMP/qxp-app/bin"
# The binaries themselves, not their wrappers: the flake below wraps them again.
cp "$BUILT/bin/.qxp-app-wrapped" "$TMP/qxp-app/bin/qxp-app"
cp "$BUILT/bin/.qxp-wrapped" "$TMP/qxp-app/bin/qxp"
cp -r "$BUILT/share" "$TMP/qxp-app/"
chmod -R u+w "$TMP/qxp-app"
tar -C "$TMP" -czf "$OUT/qxp-app-nix.tar.gz" qxp-app

# A flake of the binary, on the same nixpkgs it was built with, so the
# libraries it links come from the Nix cache as they are.
REV=$(sed -n 's/.*"rev": "\([0-9a-f]*\)".*/\1/p' flake.lock)
[ "$(echo "$REV" | wc -l)" -eq 1 ] && [ -n "$REV" ] || { echo "expected one pinned nixpkgs rev in flake.lock" >&2; exit 1; }
HASH=$(nix hash file --type sha256 --sri "$OUT/qxp-app-nix.tar.gz" 2>/dev/null || nix hash file "$OUT/qxp-app-nix.tar.gz")
mkdir -p "$TMP/nix"
cp crates/qxp-app/runtime.nix "$TMP/nix/"
cat > "$TMP/nix/flake.nix" <<EOF
{
  description = "qxp: the desktop app for Linux, prebuilt";

  inputs.nixpkgs.url = "github:NixOS/nixpkgs/$REV";

  outputs = { self, nixpkgs }:
    let
      pkgs = nixpkgs.legacyPackages.x86_64-linux;
    in
    {
      packages.x86_64-linux.default = pkgs.stdenv.mkDerivation {
        pname = "qxp-app";
        version = "$STAMP";
        src = pkgs.fetchurl {
          url = "https://$HOST/app/qxp-app-nix.tar.gz";
          hash = "$HASH";
        };
        nativeBuildInputs = [ pkgs.autoPatchelfHook pkgs.wrapGAppsHook3 ];
        inherit (import ./runtime.nix pkgs) buildInputs preFixup;
        installPhase = "cp -r . \$out";
        meta.mainProgram = "qxp-app";
      };
    };
}
EOF
(cd "$TMP/nix" && nix flake lock 2>/dev/null)
tar -C "$TMP" -czf "$OUT/nix.tar.gz" nix

echo "   arch package"
cat > "$TMP/arch.sh" <<'EOF'
set -e
. /repo/crates/qxp-app/PKGBUILD
pacman -Syu --noconfirm --needed base-devel "${depends[@]}" "${makedepends[@]}" >/dev/null
useradd -m b
su b -c 'cd /repo/crates/qxp-app && BUILDDIR=~/build PKGDEST=~/pkg SRCDEST=~/src makepkg --noconfirm >/dev/null'
cp /home/b/pkg/qxp-app-*.pkg.tar.zst /out/qxp-app-x86_64.pkg.tar.zst
EOF
podman run --rm -v "$PWD:/repo:ro" -v "$OUT:/out" -v "$TMP/arch.sh:/arch.sh:ro" docker.io/library/archlinux:latest bash /arch.sh

# Last: a stamp only beside complete downloads.
echo "$STAMP" > "$OUT/stamp"
echo "   built $STAMP"
