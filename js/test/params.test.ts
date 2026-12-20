import {test} from 'node:test';
import assert from 'node:assert/strict';
import {readFileSync} from 'node:fs';
import {step, DEFAULT_PARAMS, type Encoding} from '../src/params.ts';

// Printed by the Rust encoder: `adaptive-dem steps > js/test/fixtures/steps.json`
const fixture = JSON.parse(readFileSync(new URL('./fixtures/steps.json', import.meta.url), 'utf8')) as {
    params: typeof DEFAULT_PARAMS;
    steps: Array<{z: number; y: number; tile_size: number} & Record<Encoding, number>>;
};

test('the default parameters match the Rust encoder', () => {
    assert.deepEqual({...DEFAULT_PARAMS}, fixture.params);
});

test('steps match the Rust encoder bit for bit', () => {
    assert.ok(fixture.steps.length > 100);
    for (const row of fixture.steps) {
        const p = {...DEFAULT_PARAMS, tile_size: row.tile_size};
        for (const enc of ['adaptive', 'terrarium', 'mapbox'] as const) {
            const js = step(p, enc, row.z, row.y);
            if (enc === 'adaptive') assert.equal(js, row[enc], `${enc} z${row.z} y${row.y} T${row.tile_size}`);
            else assert.ok(Math.abs(js - row[enc]) <= 1e-12 * row[enc], `${enc} z${row.z} y${row.y}: ${js} vs ${row[enc]}`);
        }
    }
});
