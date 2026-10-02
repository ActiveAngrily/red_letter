import sharp from 'sharp';
import { readFile, writeFile, readdir } from 'node:fs/promises';
import { fileURLToPath } from 'node:url';
import path from 'node:path';

const root = path.dirname(fileURLToPath(import.meta.url));
const files = await readdir(root);
if (process.argv.includes('--bounds')) {
  const bounds = {};
  for (const name of files.filter(name => /^0[1-5]-light\.svg$/.test(name))) {
    const { data, info } = await sharp(await readFile(path.join(root, name)))
      .ensureAlpha().raw().toBuffer({ resolveWithObject: true });
    let left = info.width, top = info.height, right = -1, bottom = -1;
    for (let y = 0; y < info.height; y++) {
      for (let x = 0; x < info.width; x++) {
        if (data[(y * info.width + x) * info.channels + info.channels - 1] > 8) {
          left = Math.min(left, x); right = Math.max(right, x);
          top = Math.min(top, y); bottom = Math.max(bottom, y);
        }
      }
    }
    if (right < left) throw new Error(`Empty artwork: ${name}`);
    bounds[name] = [left, top, right - left + 1, bottom - top + 1];
  }
  await writeFile(path.join(root, 'bounds.json'), JSON.stringify(bounds, null, 2));
  console.log(`Measured ${Object.keys(bounds).length} outlined wordmarks.`);
} else {
  const artworks = files.filter(name => name === 'comparison.svg' || /^0[1-5]-board\.svg$/.test(name));
  for (const name of artworks) {
    await sharp(await readFile(path.join(root, name)))
      .png().toFile(path.join(root, name.replace('.svg', '.png')));
  }
  console.log(`Rendered ${artworks.length} presentation PNGs.`);
}
