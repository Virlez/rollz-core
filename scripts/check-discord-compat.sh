#!/bin/sh
set -eu
ROOT=$(cd "$(dirname "$0")/.." && pwd)
TEMP=$(mktemp -d)
trap 'rm -rf "$TEMP"' EXIT
# A source snapshot, no changes to the live Rollz repo or Discord.
git clone --quiet https://github.com/Virlez/rollz.git "$TEMP/reference"
cd "$TEMP/reference"
git checkout --quiet aa3071a3a71f85a922eb43984670eabe24a3d211
npm ci --ignore-scripts --no-audit --no-fund
cp -r "$ROOT/js" "$ROOT/pkg" packages/core/
cp "$ROOT/package.json" packages/core/package.json
npm run build --workspace @rollz/discord-bot
cp "$ROOT/tests/bot-smoke.mjs" ./bot-smoke.mjs
node bot-smoke.mjs
