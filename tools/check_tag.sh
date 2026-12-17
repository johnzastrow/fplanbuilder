#!/usr/bin/env bash
# Fails unless the tag given is "v" followed by the version in Cargo.toml.
set -euo pipefail
cd "$(dirname "$0")/.."
version=$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -n 1)
if [ -z "$version" ] || [ "${1:-}" != "v$version" ]; then
  echo "The tag is '${1:-}' but Cargo.toml says version '$version', so the tag should be 'v$version'." >&2
  exit 1
fi
echo "Tag and version agree: $version"
