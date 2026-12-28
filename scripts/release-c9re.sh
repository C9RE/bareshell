#!/usr/bin/env bash
# A release of our fork. The programs are built on Windows; the list of files is signed here, with the private key from the
# vault, so the key never touches the build PC.
#   scripts/release-c9re.sh prepare [ssh host]   build this commit there, fetch WinRust.exe, sign: everything lands in data/release
#   scripts/release-c9re.sh publish <notes.md>   put data/release on GitHub
# data/release.env (not in git) names the build PC, its folder and the command that hands over the key:
#   BUILD_HOST=my-pc   BUILD_DIR='C:\build'   WITH_KEY='vault run signing-key=WINRUST_SIGNING_SEED --'
set -euo pipefail
cd "$(dirname "$0")/.."
if [[ -f data/release.env ]]; then source data/release.env; fi
version="v$(tr -d '[:space:]' < VERSION)"
out=data/release/$version
repo=C9RE/bareshell
[[ $version =~ ^v[0-9]+(\.[0-9]+){2}$ ]] || { echo "VERSION must have three numbers"; exit 1; }
if cmp -s release-key.pub update-key.pub; then echo "release-key.pub is still the WinRust authors' key: make our own first"; exit 1; fi

verify() { # the signature must hold with the key that is inside the installer
    python3 -I - "$1" release-key.pub <<'P'
import sys, hashlib, pathlib
from cryptography.hazmat.primitives.asymmetric.ed25519 import Ed25519PublicKey
d = pathlib.Path(sys.argv[1]); m = (d / "manifest.txt").read_bytes()
Ed25519PublicKey.from_public_bytes(bytes.fromhex(open(sys.argv[2]).read().strip())).verify(bytes.fromhex((d / "manifest.sig").read_text().strip()), m)
assert hashlib.sha256((d / "WinRust.exe").read_bytes()).hexdigest() + " WinRust.exe" in m.decode().splitlines(), "WinRust.exe is not the signed one"
print("signature and file match")
P
}

remote_build() { # what runs on the build PC
    printf '$env:BUILD_DIR = "%s"\n' "$BUILD_DIR"
    cat <<'PS'
$ErrorActionPreference = 'Stop'; $ProgressPreference = 'SilentlyContinue'
Set-Location $env:BUILD_DIR
if (!(Test-Path rel)) { mkdir rel | Out-Null }
Get-ChildItem rel -Force | Where-Object Name -ne 'target' | Remove-Item -Recurse -Force
Expand-Archive release-src.zip rel
Set-Location rel
cmd /c "powershell -NoProfile -ExecutionPolicy Bypass -File scripts\build-plugins.ps1 2>&1"
if ($LASTEXITCODE) { exit 1 }
cmd /c "cargo build --release --locked -p plugin-launcher 2>&1"
if ($LASTEXITCODE) { exit 1 }
PS
}

case "${1:-}" in
prepare)
    host=${2:-${BUILD_HOST:?name the build PC in data/release.env}}
    : "${BUILD_DIR:?}" "${WITH_KEY:?}"
    remote=${BUILD_DIR//\\//}
    [[ -z $(git status --porcelain) ]] || { echo "commit first: a release is one commit"; exit 1; }
    mkdir -p "$out"
    git rev-parse HEAD > "$out/commit" # now: HEAD may move while it builds
    git archive --format=zip -o "$out/src.zip" HEAD
    scp -q "$out/src.zip" "$host:$remote/release-src.zip"
    # its own folder, with the build output kept next to it so that the next release only rebuilds what changed
    # encoded: the shell on the other side would fill in the $ variables itself
    ssh "$host" "powershell -NoProfile -EncodedCommand $(remote_build | iconv -t UTF-16LE | base64 -w0)"
    scp -q "$host:$remote/rel/target/release/plugin-launcher.exe" "$out/WinRust.exe"
    printf 'winrust-manifest 1\nversion %s\n%s WinRust.exe\n' "$version" "$(sha256sum "$out/WinRust.exe" | cut -d' ' -f1)" > "$out/manifest.txt"
    RUSTFLAGS='-C target-feature=-crt-static' cargo build -q --release -p winrust-sign # .cargo/config.toml is for Windows
    $WITH_KEY target/release/winrust-sign sign "$out/manifest.txt" "$out/manifest.sig"
    verify "$out"
    echo "ready in $out"
    ;;
publish)
    notes=${2:?notes file}
    verify "$out"
    commit=$(cat "$out/commit")
    git fetch -q origin
    git merge-base --is-ancestor "$commit" origin/clean || { echo "push $commit first"; exit 1; }
    cp "$out/WinRust.exe" "$out/Bareshell.exe" # the same file under its name, for people; WinRust.exe is what the updater asks for
    gh release create "$version" "$out/Bareshell.exe" "$out/WinRust.exe" "$out/manifest.txt" "$out/manifest.sig" --repo "$repo" --target "$commit" --title "Bareshell ${version#v}" --notes-file "$notes"
    ;;
*) sed -n 2,6p "$0"; exit 1 ;;
esac
