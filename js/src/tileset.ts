// TileJSON handling shared by the MapLibre and Mapbox plugins.

import {DEFAULT_PARAMS, type Encoding, type Params} from './params.ts';

export interface Tileset {
    encoding: Encoding;
    params: Params;
    /** Absolute tile URL templates. */
    templates: string[];
    scheme: 'xyz' | 'tms';
}

interface TileJSONLike {
    tiles?: string[];
    encoding?: string;
    scheme?: string;
    tileSize?: number;
    adaptive_dem?: Partial<Params> & {version?: number};
    [key: string]: unknown;
}

/** Reads a TileJSON fetched from `url`; relative tile URLs are resolved against it. */
export function readTileset(tj: TileJSONLike, url: string): Tileset {
    const encoding = (tj.encoding ?? 'mapbox') as Encoding;
    if (encoding !== 'adaptive' && encoding !== 'terrarium' && encoding !== 'mapbox') {
        throw new Error(`adaptive-dem: unknown encoding ${JSON.stringify(tj.encoding)} in ${url}`);
    }
    const ad = tj.adaptive_dem ?? {};
    if (encoding === 'adaptive' && (ad.version ?? 1) !== 1) {
        throw new Error(`adaptive-dem: ${url} is format version ${ad.version}; this plugin reads version 1`);
    }
    const params: Params = {
        base: ad.base ?? DEFAULT_PARAMS.base,
        k: ad.k ?? DEFAULT_PARAMS.k,
        eps_min: ad.eps_min ?? DEFAULT_PARAMS.eps_min,
        tile_size: ad.tile_size ?? tj.tileSize ?? DEFAULT_PARAMS.tile_size,
    };
    const templates = (tj.tiles ?? []).map((t) => resolveTemplate(t, url));
    if (templates.length === 0) throw new Error(`adaptive-dem: ${url} lists no tiles`);
    return {encoding, params, templates, scheme: tj.scheme === 'tms' ? 'tms' : 'xyz'};
}

/** Resolves a template against a base URL without escaping its `{z}`, `{x}`, `{y}`. */
export function resolveTemplate(template: string, base: string): string {
    const marked = template.replace(/\{([a-z-]+)\}/g, '__ADEM_$1__');
    const abs = new URL(marked, base).href;
    return abs.replace(/__ADEM_([a-z-]+)__/g, '{$1}');
}

const matchers = new Map<string, RegExp>();

/** The tile a URL made from `template` names, or null. */
export function matchTile(url: string, template: string): {z: number; x: number; y: number} | null {
    let re = matchers.get(template);
    if (!re) {
        const parts = template.split(/(\{z\}|\{x\}|\{y\})/);
        const body = parts.map((p) => (p === '{z}' || p === '{x}' || p === '{y}') ? '(\\d+)' : p.replace(/[.*+?^${}()|[\]\\]/g, '\\$&')).join('');
        re = new RegExp(`^${body}$`);
        matchers.set(template, re);
    }
    const m = re.exec(url);
    if (!m) return null;
    const names = template.match(/\{z\}|\{x\}|\{y\}/g)!;
    const v: Record<string, number> = {};
    names.forEach((name, i) => { v[name] = Number(m[i + 1]); });
    return {z: v['{z}']!, x: v['{x}']!, y: v['{y}']!};
}

/**
 * The TileJSON the map should see: tiles go through the plugin's protocol, and `adaptive` tiles, which the plugin
 * turns into Terrarium, are announced as `terrarium`.
 */
export function rewriteTileJSON(tj: TileJSONLike, ts: Tileset, protocol: string): TileJSONLike {
    return {
        ...tj,
        tiles: ts.templates.map((t) => `${protocol}://${t}`),
        encoding: ts.encoding === 'adaptive' ? 'terrarium' : ts.encoding,
        tileSize: ts.params.tile_size,
    };
}
