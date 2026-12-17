#!/bin/sh
set -eu
cd "$(dirname "$0")/../.."
# Optional export dependencies only. Install outside the source tree.
deps=$(mktemp -d)
npm install --prefix "$deps" --no-fund --no-audit sharp@0.34.5 fontkit@2.0.4 fflate@0.8.2
NODE_PATH="$deps/node_modules" node app/og-image/kit.cjs
