# adaptive-dem

MapLibre GL JS and Mapbox GL JS plugins for [adaptive-dem](https://github.com/mapgrove/adaptive-dem) elevation
tiles: zoom-adaptive terrain tiles at less than half the size of Terrain-RGB, with an error bound you choose.

```sh
npm install adaptive-dem
```

## MapLibre GL JS 6

```js
import * as maplibregl from 'maplibre-gl';
import {installAdaptiveDem} from 'adaptive-dem';

installAdaptiveDem(maplibregl);
map.addSource('dem', {type: 'raster-dem', url: 'adem://https://example.com/tiles/tiles.json'});
map.setTerrain({source: 'dem'});
```

## Mapbox GL JS 3

```js
import {adaptiveDemTransformRequest} from 'adaptive-dem';

const map = new mapboxgl.Map({container, style, transformRequest: adaptiveDemTransformRequest()});
map.addSource('dem', {type: 'raster-dem', url: 'adem://https://example.com/tiles/tiles.json', encoding: 'terrarium'});
```

The Mapbox path is covered by unit tests but not yet verified on a live Mapbox map.

Tiles are made with the `adaptive-dem` CLI; the format, the encoder and a demo are in the
[repository](https://github.com/mapgrove/adaptive-dem).

## License

BSD-3-Clause.
