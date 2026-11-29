#!/usr/bin/env bash
# Keep every crate, Cargo lockfile-facing manifest, and npm package on the same
# version. With --tag, also require the release tag (vX.Y.Z) to match.
set -euo pipefail

cd "$(dirname "$0")/.."

fail() {
    echo "version check failed: $*" >&2
    exit 1
}

version=$(grep -m1 '^version = "' Cargo.toml | cut -d '"' -f2)
[ -n "$version" ] || fail "cannot read package version from Cargo.toml"

for file in Cargo.toml railid-tpm/Cargo.toml railid-capi/Cargo.toml node/Cargo.toml; do
    actual=$(grep -m1 '^version = "' "$file" | cut -d '"' -f2)
    [ "$actual" = "$version" ] || fail "$file has $actual, expected $version"
done

package=$(sed -n 's/.*"version": "\([^"]*\)".*/\1/p' node/package.json | head -n1)
[ "$package" = "$version" ] || fail "node/package.json has $package, expected $version"

lock=$(sed -n 's/.*"version": "\([^"]*\)".*/\1/p' node/package-lock.json | head -n1)
[ "$lock" = "$version" ] || fail "node/package-lock.json has $lock, expected $version"

for lockfile in Cargo.lock railid-capi/Cargo.lock node/Cargo.lock railid-tpm/Cargo.lock; do
    [ -f "$lockfile" ] || fail "missing $lockfile"
done

if [ "${1:-}" = "--tag" ]; then
    tag="${GITHUB_REF_NAME:-${2:-}}"
    tag="${tag#v}"
    [ -n "$tag" ] || fail "no tag provided (set GITHUB_REF_NAME or pass a tag)"
    [ "$tag" = "$version" ] || fail "tag $tag does not match version $version"
fi

echo "versions consistent: $version"
