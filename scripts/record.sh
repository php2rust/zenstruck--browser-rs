#!/usr/bin/env bash
# Record vectors from real PHP (the oracle) for the Rust tests.
#
#   scripts/record.sh TARGET
#
# Each target runs oracle/recorders/<target>.php in the oracle image
# (oracle/Dockerfile: PHP 8.4.27) and writes its JSON under
# crates/browser/tests/data/. The recorders load zenstruck/browser and its
# dependencies from a Composer install of oracle/composer.json, made in
# upstream/oracle-vendor/ with the composer:2 image on first use, and
# upstream's test kernel from upstream/zenstruck/browser
# (scripts/fetch-upstream.sh).
set -euo pipefail
root=$(cd "$(dirname "$0")/.." && pwd)
cd "$root"
export MSYS_NO_PATHCONV=1

docker=${DOCKER:-docker}
data=crates/browser/tests/data
vendor=upstream/oracle-vendor
image=php2rust-browser-oracle:8.4.27

install() {
    [[ -f $vendor/vendor/autoload.php ]] && return 0
    mkdir -p "$vendor"
    cp oracle/composer.json "$vendor/composer.json"
    $docker run --rm -v "$root/$vendor:/app" -w /app composer:2 \
        install --no-interaction --no-dev --ignore-platform-reqs >&2
}

target=${1:?usage: scripts/record.sh TARGET}
[[ -f oracle/recorders/$target.php ]] || { echo "no recorder oracle/recorders/$target.php" >&2; exit 2; }
install
$docker build -q -t "$image" oracle >/dev/null

tmp=$(mktemp)
$docker run --rm -v "$root:/work:ro" -v "$root/$vendor:/oracle:ro" "$image" \
    "oracle/recorders/$target.php" > "$tmp"
python3 -c 'import json, sys; json.load(sys.stdin.buffer)' < "$tmp"
mkdir -p "$data"
mv "$tmp" "$data/$target.json"
echo "wrote $data/$target.json" >&2
