// Prints {tileset: {zoom: bytes, total: bytes}} for the demo page.
import {readdirSync, statSync} from 'node:fs';
import {join} from 'node:path';
const [root, ...names] = process.argv.slice(2);
const out = {};
for (const name of names) {
    const sizes = {total: 0};
    for (const z of readdirSync(join(root, name)).filter((d) => /^\d+$/.test(d))) {
        let sum = 0;
        for (const x of readdirSync(join(root, name, z))) {
            for (const y of readdirSync(join(root, name, z, x))) sum += statSync(join(root, name, z, x, y)).size;
        }
        sizes[z] = sum;
        sizes.total += sum;
    }
    out[name] = sizes;
}
console.log(JSON.stringify(out, null, 2));
