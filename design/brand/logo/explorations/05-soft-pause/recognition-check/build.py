"""Matched intact-r control and native-size review; uses the existing lettering tools."""
from pathlib import Path
from xml.etree import ElementTree as ET
from zipfile import ZipFile, ZIP_DEFLATED
import base64
import hashlib
import json
import subprocess
import sys

HERE = Path(__file__).resolve().parent
BASE = HERE.parent
sys.path.insert(0, str(BASE / 'sources'))
import refine as r

NS = '{http://www.w3.org/2000/svg}'
before = {p: hashlib.sha256(p.read_bytes()).hexdigest() for p in BASE.rglob('*')
          if p.is_file() and HERE not in p.parents and '__pycache__' not in p.parts}

# Keep the actual delivered recommendation, including its canvas and positions.
for stem in ('wordmark', 'compact', 'compact-16'):
    tree = ET.parse(BASE / f'{stem}-mono.svg')
    tree.write(HERE / f'{stem}-pause.svg', encoding='unicode')
    root = tree.getroot()
    group = next(e for e in root.iter() if e.get('id') == 'initial')
    for child in list(group):
        group.remove(child)
    cfg = r.SMALL if stem == 'compact-16' else r.MASTER
    ET.SubElement(group, NS + 'path', {'id': 'r-intact', 'fill': r.INK,
                                     'd': r.glyph('r', cfg['weight'], cfg['opsz'])})
    root.find(NS + 'title').text = 'Matched intact r control'
    root.set('aria-label', 'Matched intact r control')
    tree.write(HERE / f'{stem}-intact.svg', encoding='unicode')

# Render the saved SVGs, not a second reconstruction of the lettering.
subprocess.run(['node', '--input-type=module', '-e', r'''
import sharp from 'sharp';
import {readFile,writeFile} from 'node:fs/promises';
import assert from 'node:assert/strict';
const dir = process.argv[1];
for (const kind of ['pause','intact']) {
  for (const width of [120,160,200]) {
    const svg=await readFile(`${dir}/wordmark-${kind}.svg`);
    const png=await sharp(svg).resize(width,null).flatten({background:'#FFFFFF'}).png().toBuffer();
    await writeFile(`${dir}/wordmark-${kind}-${width}.png`,png);
    const meta=await sharp(png).metadata();assert.equal(meta.width,width);
  }
  for (const size of [64,32,16]) {
    const svg=await readFile(`${dir}/compact${size===16?'-16':''}-${kind}.svg`);
    const png=await sharp(svg).resize(size,size).flatten({background:'#FFFFFF'}).png().toBuffer();
    await writeFile(`${dir}/compact-${kind}-${size}.png`,png);
    if (size===16) await sharp(png).resize(128,128,{kernel:'nearest'}).png().toFile(`${dir}/compact-${kind}-16-nearest.png`);
  }
}
''', str(HERE)], cwd=BASE.parents[1], check=True)


def raster(name, x, y, width=None):
    from PIL import Image
    file = HERE / name
    with Image.open(file) as im:
        w, h = im.size
    width = width or w
    data = base64.b64encode(file.read_bytes()).decode()
    return f'<image x="{x}" y="{y}" width="{width}" height="{h*width/w}" href="data:image/png;base64,{data}"/>'


parts = [r.rect(0,0,860,1050,'#FFFFFF'), r.line('RED LETTER / MATCHED MONOCHROME CHECK',24,32,11,r.CRIMSON,650),
         r.label('Does the pause hold up?',23,81,34,family='Newsreader',weight=550),
         r.line('Same Newsreader 600/18, glyph positions, canvas and scale. Only the first r changes.',24,115,12,r.GRAY),
         r.line('SOFT PAUSE',158,158,12,r.INK,650),r.line('INTACT r / CONTROL',527,158,12,r.INK,650)]
for i, width in enumerate((160,200,120)):
    y = 180+i*84
    parts += [r.line(f'{width}px',24,y+24,12,r.GRAY), raster(f'wordmark-pause-{width}.png',158,y),
              raster(f'wordmark-intact-{width}.png',527,y)]
parts += [r.line('120px is the stress case; it remains below the proposed 160px minimum.',24,445,12,r.GRAY),
          r.rect(24,467,812,1,r.LINE),r.line('390px MOBILE HEADER / 200px WORDMARK / ONE COLOR',24,503,11,r.INK,650)]
for kind, x in [('pause',24),('intact',446)]:
    p = [r.rect(0,0,390,106,'#FFFFFF'),r.line('9:41',24,24,12,r.INK,650)]
    for y in (66,71,76):p.append(r.rect(24,y,18,1.5,r.INK))
    p += [raster(f'wordmark-{kind}-200.png',95,48),
          '<circle cx="344" cy="68" r="6" fill="none" stroke="#242325" stroke-width="1.6"/><path d="M348.5 72.5L353 77" stroke="#242325" stroke-width="1.6"/>',
          r.rect(20,101,350,1,r.LINE)]
    (HERE/f'header-{kind}.svg').write_text(r.svg(''.join(p),390,106,'Native 390px mobile header / '+kind))
    parts.append(f'<svg x="{x}" y="{526}" width="390" height="106" viewBox="0 0 390 106">'+''.join(p)+'</svg>')
parts += [r.line('COMPACT / NATIVE 64px, 32px, 16px',24,689,11,r.INK,650),
          r.line('The 16px pair uses the same heavier 640/18 instance and optical footprint.',24,716,12,r.GRAY)]
for kind, x in [('pause',158),('intact',527)]:
    for size, dx in [(64,0),(32,104),(16,173)]:
        parts.append(raster(f'compact-{kind}-{size}.png',x+dx,750+64-size))
    parts += [raster(f'compact-{kind}-16-nearest.png',x,847),
              r.line('Same 16px raster x8',x+142,910,10,r.GRAY)]
parts += [r.line('Native PNGs are placed at their true size. Enlargements use exact nearest-neighbor sampling.',24,1018,11,r.GRAY)]
(HERE/'comparison.svg').write_text(r.svg(''.join(parts),860,1050,'Soft Pause and intact r / matched native-size comparison'))
subprocess.run(['node','--input-type=module','-e',r'''
import sharp from 'sharp';
import {readFile} from 'node:fs/promises';
const dir=process.argv[1];
for (const name of ['comparison','header-pause','header-intact']) await sharp(await readFile(`${dir}/${name}.svg`)).png().toFile(`${dir}/${name}.png`);
await sharp(`${dir}/comparison.png`).extract({left:0,top:132,width:860,height:197}).png().toFile(`${dir}/comparison-summary.png`);
''', str(HERE)],cwd=BASE.parents[1],check=True)

# A small, runnable check verifies the control and exact native raster enlargements.
from PIL import Image, ImageChops
report = {'reader_test_completed': False, 'method': 'Matched vector/raster comparison and designer inspection; reader exercise prepared separately', 'wordmark_differences': {}}
for stem in ('wordmark','compact','compact-16'):
    a = ET.parse(HERE/f'{stem}-pause.svg').getroot()
    b = ET.parse(HERE/f'{stem}-intact.svg').getroot()
    assert a.get('viewBox') == b.get('viewBox')
    ordinary = lambda tree: [(e.get('id'),dict(e.attrib)) for e in tree.iter() if e.get('id','').startswith('letter-')]
    assert ordinary(a) == ordinary(b), 'Every ordinary glyph and position must match'
    groups = lambda tree: next(e.get('transform') for e in tree.iter() if e.get('id')=='initial')
    assert groups(a) == groups(b), 'Initial scale and placement must match'
for width in (120,160,200):
    a = Image.open(HERE/f'wordmark-pause-{width}.png').convert('RGB')
    b = Image.open(HERE/f'wordmark-intact-{width}.png').convert('RGB')
    delivered = Image.open(BASE/f'previews/wordmark-mono-{width}.png').convert('RGB')
    assert a.tobytes() == delivered.tobytes(), 'Recommendation must reproduce the supplied preview exactly'
    assert a.size == b.size
    diff = ImageChops.difference(a,b)
    box = diff.getbbox()
    assert box and box[2] < width*.11 and box[3] < a.height*.7, 'Only the first shoulder may change'
    report['wordmark_differences'][str(width)] = {'canvas_px':list(a.size),'changed_region_px':list(box),
        'nominal_horizontal_opening_px':round(r.MASTER['gap']*width/(r.bounds(r.MASTER)[2]-r.bounds(r.MASTER)[0]+2),2)}
for kind in ('pause','intact'):
    small = Image.open(HERE/f'compact-{kind}-16.png').convert('RGBA')
    big = Image.open(HERE/f'compact-{kind}-16-nearest.png').convert('RGBA')
    assert small.resize((128,128),Image.Resampling.NEAREST).tobytes() == big.tobytes()
assert all(hashlib.sha256(p.read_bytes()).hexdigest()==digest for p,digest in before.items()), 'Existing proposal changed'
report.update({'matched_font_and_spacing':True,'recommended_native_pixels_match_delivered_previews':True,
               'exact_nearest_enlargements':True,'existing_proposal_files_unchanged':len(before)})
(HERE/'checks.json').write_text(json.dumps(report,indent=2)+'\n')
print(json.dumps(report,indent=2))

# Portable review: the logos and interface labels are already outlined.
with ZipFile(HERE/'recognition-check.zip','w',ZIP_DEFLATED) as z:
    for file in sorted(HERE.iterdir()):
        if file.is_file() and file.suffix!='.zip': z.write(file,Path('recognition-check')/file.name)
with ZipFile(HERE/'recognition-check.zip') as z: assert z.testzip() is None
