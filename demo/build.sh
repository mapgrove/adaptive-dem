#!/usr/bin/env bash
# Builds the demo: three tilesets of the same area, the MapLibre files and the plugin.
#   DEM=path/to/terrarium/folder demo/build.sh    (a folder with {13}/{x}/{y}.png; downloaded when missing)
set -euo pipefail
cd "$(dirname "$0")/.."
BOUNDS=7.5,45.85,8.1,46.15          # Zermatt and the Matterhorn
DEM=${DEM:-demo/data/terrarium}
[ -d "$DEM/13" ] || node demo/fetch_dem.mjs --bounds $BOUNDS --zoom 13 --out "$DEM"

cargo build --release -p adaptive-dem-cli
BIN=target/release/adaptive-dem
build() {
    local name=$1; shift
    rm -rf "demo/data/$name"
    echo "== $name"
    "$BIN" build --terrarium "$DEM" --terrarium-zoom 13 --bounds $BOUNDS --minzoom 8 --maxzoom 12 \
        --effort 9 --verify --out "demo/data/$name" "$@"
}
build reference --encoding mapbox --k 0   # what Terrain-RGB tiles hold today: 0.1 m at every zoom
build terrarium --encoding terrarium      # compatible: plain Terrarium, read without the plugin
build adaptive --encoding adaptive        # smallest: needs the plugin

node demo/sizes.mjs demo/data reference terrarium adaptive > demo/data/sizes.json
(cd js && npm ci --silent && npm run build --silent)
mkdir -p demo/vendor && cp js/node_modules/maplibre-gl/dist/maplibre-gl*.{mjs,css} demo/vendor/
echo "built; serve with: node demo/serve.mjs  and open http://localhost:8457/demo/"
