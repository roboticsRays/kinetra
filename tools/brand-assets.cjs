// Run with Node and sharp after replacing the supplied 2172 × 724 artwork.
const fs = require('node:fs');
const path = require('node:path');
const sharp = require('sharp');
const dir = path.join(__dirname, '../assets/ui');
const file = name => path.join(dir, 'kinetra' + name);

async function build() {
    // All headers use the original lettering. Only trim the page margins.
    const source = sharp(file('.png'));
    await source.clone().extract({left:144, top:169, width:1885, height:390})
        .resize(328).png().toFile(file('-logo.png'));
    const size = 468;
    const mark = await source.clone().extract({left:139, top:130, width:size, height:size})
        .ensureAlpha().raw().toBuffer();
    // Remove only the exterior white paper, keeping the white face of the device.
    for (let y = 0; y < size; y++) {
        for (const step of [1, -1]) {
            for (let x = step > 0 ? 0 : size - 1; x >= 0 && x < size; x += step) {
                const i = 4 * (y * size + x);
                const white = Math.min(mark[i], mark[i+1], mark[i+2]);
                if (white < 20) break;
                mark[i+3] = white > 242 ? 0 : 255 - white;
                mark[i] = 0;
                mark[i+1] = Math.max(0, mark[i+1] - white);
            }
        }
    }
    const icon = sharp(mark, {raw: {width:size, height:size, channels:4}});
    await icon.clone().resize(128).png().toFile(file('-icon.png'));
    const sizes = [16, 24, 32, 48, 64, 128, 256];
    const head = Buffer.alloc(6 + sizes.length * 16);
    head.writeUInt16LE(1, 2);
    head.writeUInt16LE(sizes.length, 4);
    let offset = head.length;
    const chunks = [head];
    for (const [i, side] of sizes.entries()) {
        const png = await icon.clone().resize(side).png().toBuffer();
        const p = 6 + 16 * i;
        head[p] = head[p+1] = side % 256;
        head.writeUInt16LE(1, p+4);
        head.writeUInt16LE(32, p+6);
        head.writeUInt32LE(png.length, p+8);
        head.writeUInt32LE(offset, p+12);
        chunks.push(png);
        offset += png.length;
    }
    fs.writeFileSync(file('.ico'), Buffer.concat(chunks));
}
build().catch(err => { console.error(err); process.exitCode = 1; });
