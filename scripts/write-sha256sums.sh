#!/usr/bin/env bash
# Hash GitHub Release assets and write SHA256SUMS.txt.
# Usage: write-sha256sums.sh <tag> [repo]
set -euo pipefail

tag="${1:?tag required}"
repo="${2:-${GITHUB_REPOSITORY:-}}"
if [[ -z "$repo" ]]; then
  echo "repository required" >&2
  exit 1
fi

dist="${SHA256_DIST:-dist}"
mkdir -p "$dist"
# Drop a previous checksum file so a rerun cannot hash a stale copy.
rm -f "$dist/SHA256SUMS.txt"

gh release download "$tag" --dir "$dist" --clobber --repo "$repo"

shopt -s nullglob
assets=()
for f in "$dist"/*; do
  base="$(basename "$f")"
  if [[ "$base" == "SHA256SUMS.txt" ]]; then
    continue
  fi
  if [[ -f "$f" ]]; then
    assets+=("$base")
  fi
done

if [[ ${#assets[@]} -eq 0 ]]; then
  echo "no release assets to hash" >&2
  exit 1
fi

(
  cd "$dist"
  # Stable order so the checksum file is reproducible.
  printf '%s\n' "${assets[@]}" | LC_ALL=C sort | while IFS= read -r name; do
    shasum -a 256 "$name"
  done > SHA256SUMS.txt
)

need() {
  local pattern="$1"
  local label="$2"
  if ! printf '%s\n' "${assets[@]}" | grep -Eq "$pattern"; then
    echo "missing $label asset matching /$pattern/" >&2
    return 1
  fi
}

missing=0
need 'aarch64\.dmg$' 'macOS Apple Silicon' || missing=1
need '(x64|x86_64).*\.dmg$' 'macOS Intel' || missing=1
need '\.(exe|msi)$' 'Windows installer' || missing=1
if [[ "$missing" -ne 0 ]]; then
  echo "SHA256SUMS.txt not uploaded because required Mac/Windows artifacts are absent:" >&2
  printf '  %s\n' "${assets[@]}" >&2
  exit 1
fi

if [[ "${UPLOAD_SHA256SUMS:-0}" == "1" ]]; then
  gh release upload "$tag" "$dist/SHA256SUMS.txt" --clobber --repo "$repo"
fi

echo "wrote $dist/SHA256SUMS.txt"
cat "$dist/SHA256SUMS.txt"
