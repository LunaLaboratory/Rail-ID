#!/usr/bin/env bash
# Keep every crate, Cargo lockfile-facing manifest, and npm package on the same
# version. With --tag, also require the release tag (vX.Y.Z) to match.
set -euo pipefail

cd "$(dirname "$0")/.."

fail() {
    echo "version check failed: $*" >&2
    exit 1
}

manifest_version() {
    cargo metadata --no-deps --format-version 1 --manifest-path "$1" \
        | grep -o '"version":"[^"]*"' \
        | head -n1 \
        | cut -d '"' -f4
}

locked_version() {
    awk -v name="$1" '
        $0 == "name = \"" name "\"" { found = 1; next }
        found && /^version = / { print; exit }
    ' "$2" | cut -d '"' -f2
}

check_lock() {
    local lockfile=$1
    local package=$2
    local actual
    actual=$(locked_version "$package" "$lockfile")
    [ -n "$actual" ] || fail "$lockfile does not contain $package"
    [ "$actual" = "$version" ] || fail "$lockfile: $package is $actual, expected $version"
}

version=$(manifest_version Cargo.toml)
[ -n "$version" ] || fail "cannot read package version from Cargo.toml"

for manifest in Cargo.toml railid-tpm/Cargo.toml railid-capi/Cargo.toml node/Cargo.toml; do
    actual=$(manifest_version "$manifest")
    [ "$actual" = "$version" ] || fail "$manifest has $actual, expected $version"
done

requirement=$(grep -m1 '^railid-tpm = { version = "' Cargo.toml | cut -d '"' -f2)
[ "$requirement" = "$version" ] ||
    fail "Cargo.toml requires railid-tpm $requirement, expected $version"

package=$(sed -n 's/.*"version": "\([^"]*\)".*/\1/p' node/package.json | head -n1)
[ "$package" = "$version" ] || fail "node/package.json has $package, expected $version"

lock=$(sed -n 's/.*"version": "\([^"]*\)".*/\1/p' node/package-lock.json | head -n1)
[ "$lock" = "$version" ] || fail "node/package-lock.json has $lock, expected $version"

if [ -f python/pyproject.toml ]; then
    python_project=$(sed -n 's/^version = "\(.*\)"/\1/p' python/pyproject.toml | tr -d '\r' | head -n1)
    [ "$python_project" = "$version" ] ||
        fail "python/pyproject.toml has $python_project, expected $version"

    python_init=$(sed -n 's/^__version__ = "\(.*\)"/\1/p' python/railid/__init__.py | tr -d '\r' | head -n1)
    [ "$python_init" = "$version" ] ||
        fail "python/railid/__init__.py has $python_init, expected $version"
fi

check_lock Cargo.lock railid
check_lock Cargo.lock railid-tpm
check_lock node/Cargo.lock railid
check_lock node/Cargo.lock railid-node
check_lock node/Cargo.lock railid-tpm
check_lock railid-capi/Cargo.lock railid
check_lock railid-capi/Cargo.lock railid-capi
check_lock railid-capi/Cargo.lock railid-tpm
check_lock railid-tpm/Cargo.lock railid-tpm

if [ "${1:-}" = "--tag" ]; then
    # An explicit tag wins so a manual retry can check a release tag while the
    # workflow itself runs from the default branch.
    tag="${2:-${GITHUB_REF_NAME:-}}"
    tag="${tag#v}"
    [ -n "$tag" ] || fail "no tag provided (set GITHUB_REF_NAME or pass a tag)"
    [ "$tag" = "$version" ] || fail "tag $tag does not match version $version"
fi

echo "versions consistent: $version"
