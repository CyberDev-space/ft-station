#!/usr/bin/env bash
# The release's two archives of one target, from its `cargo build --release --target TARGET`:
# ft-station-<build>-<os>-<arch>, each with the program, README.md, LICENSE and what
# .github/scripts/bundle.py put in BUNDLE_DIR for the target (cty.dat, the licences, Hamlib's DLLs
# on 64-bit Windows) in a folder of that name; .zip on Windows and macOS, .tar.gz on Linux, and
# beside each its SHA256 as `sha256sum` writes it.
#
#   .github/scripts/package.sh TARGET OUT_DIR BUNDLE_DIR
set -euo pipefail

target=$1
out=$2
bundle=$3
test -f "$bundle/cty.dat" || { echo "package.sh: no cty.dat in $bundle" >&2; exit 1; }

case $target in
  x86_64-*) arch=x86_64 ;;
  aarch64-*) arch=aarch64 ;;
  *) echo "package.sh: no architecture known for $target" >&2; exit 1 ;;
esac
case $target in
  *-linux-*) os=linux ext=tar.gz exe= ;;
  *-windows-*) os=windows ext=zip exe=.exe ;;
  *-apple-darwin) os=macos ext=zip exe= ;;
  *) echo "package.sh: no system known for $target" >&2; exit 1 ;;
esac

sha256() {
  if command -v sha256sum >/dev/null; then sha256sum "$1"; else shasum -a 256 "$1"; fi
}

mkdir -p "$out"
out=$(cd "$out" && pwd)
stage=$(mktemp -d)
for build in web desktop; do
  name=ft-station-$build-$os-$arch
  mkdir "$stage/$name"
  cp "target/$target/release/ft-station-$build$exe" README.md LICENSE "$stage/$name/"
  cp -R "$bundle/." "$stage/$name/"
  chmod -R u+rwX,go+rX "$stage/$name"
  rm -f "$out/$name.$ext"
  case $ext in
    tar.gz) tar -C "$stage" --owner=0 --group=0 --numeric-owner -czf "$out/$name.$ext" "$name" ;;
    # Windows has no zip in its bash; its PowerShell has, PowerShell 7's with the paths of the
    # archive written with "/", as other systems' tools want them.
    zip) if [ "$os" = windows ]; then
           "$(command -v pwsh || command -v powershell)" -NoProfile -Command "Compress-Archive -Path '$(cygpath -w "$stage/$name")' -DestinationPath '$(cygpath -w "$out/$name.$ext")'"
         else
           (cd "$stage" && zip -qr "$out/$name.$ext" "$name")
         fi ;;
  esac
  (cd "$out" && sha256 "$name.$ext" > "$name.$ext.sha256")
  echo "$out/$name.$ext"
done
rm -rf "$stage"
