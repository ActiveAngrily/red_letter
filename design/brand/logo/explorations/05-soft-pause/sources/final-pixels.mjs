// Native PNGs, exact enlargements and proof plates derived only from saved SVGs.
import sharp from 'sharp';
import {readFile,writeFile} from 'node:fs/promises';
import {fileURLToPath} from 'node:url';
import path from 'node:path';
const root=path.resolve(path.dirname(fileURLToPath(import.meta.url)),'..');
const backgrounds={mono:'#FFFFFF',light:'#FAF9F6',dark:'#242325'};
const tiles=[];
for(const [i,theme] of ['mono','light','dark'].entries()){
  const y=190+i*246;
  const rawWord=await readFile(path.join(root,`wordmark-${theme}.svg`));
  const original=await readFile(path.join(root,`originals/02-comparison-${theme}.svg`));
  await sharp(original).resize(1200,null).flatten({background:backgrounds[theme]}).png().toFile(path.join(root,`previews/original-soft-pause-${theme}.png`));
  const originalRaster=await sharp(original).resize(1200,null).ensureAlpha().raw().toBuffer({resolveWithObject:true});
  let covered=0;for(let a=3;a<originalRaster.data.length;a+=4)if(originalRaster.data[a]>128)covered++;
  if(covered<originalRaster.info.width*originalRaster.info.height*.15)throw Error('Original comparison must show the complete saved lettering');
  for(const width of [120,160,200,240,320])await sharp(rawWord).resize(width,null).flatten({background:backgrounds[theme]}).png().toFile(path.join(root,`previews/wordmark-${theme}-${width}.png`));
  await sharp(rawWord).resize(1200,null).png().toFile(path.join(root,`previews/wordmark-${theme}-transparent.png`));
  for(const [j,size] of [64,32,16].entries()){
    const raw=await readFile(path.join(root,`compact${size===16?'-16':''}-${theme}.svg`));
    const png=await sharp(raw).resize(size,size).flatten({background:backgrounds[theme]}).png().toBuffer();
    await writeFile(path.join(root,`previews/compact-${theme}-${size}.png`),png);
    await sharp(raw).resize(size,size).png().toFile(path.join(root,`previews/compact-${theme}-${size}-transparent.png`));
    tiles.push({input:png,left:[132,250,345][j],top:y+36+64-size});
    for(const [k,shape] of ['square','circle'].entries()){
      const source=await readFile(path.join(root,`contexts/avatar-${shape}${size===16?'-16':''}-${theme}.svg`));
      const avatar=await sharp(source).resize(size,size).png().toBuffer();
      await writeFile(path.join(root,`previews/avatar-${shape}-${theme}-${size}.png`),avatar);
      tiles.push({input:avatar,left:[132,250,345][j]+420+k*395,top:y+36+64-size});
    }
    if(size===16){
      const enlarged=await sharp(png).resize(128,128,{kernel:'nearest'}).png().toBuffer();
      await writeFile(path.join(root,`previews/compact-${theme}-16-nearest.png`),enlarged);
      tiles.push({input:enlarged,left:132,top:y+112});
      const standard=await sharp(await readFile(path.join(root,`compact-${theme}.svg`))).resize(16,16).flatten({background:backgrounds[theme]}).png().toBuffer();
      await writeFile(path.join(root,`previews/compact-standard-${theme}-16.png`),standard);
    }
  }
  // One extra native check just below the 32px switch.
  await sharp(await readFile(path.join(root,`compact-16-${theme}.svg`))).resize(24,24).flatten({background:backgrounds[theme]}).png().toFile(path.join(root,`previews/compact-optical-${theme}-24.png`));
}
const font='sans-serif';
const labels=Buffer.from(`<svg width="1400" height="980"><rect width="1400" height="980" fill="#EEECE8"/><g font-family="${font}" fill="#242325"><text x="32" y="44" font-size="22">Final compact proof / native pixels and identical enlarged rasters</text><text x="32" y="79" font-size="13">64 / 32 use the exact wordmark initial. 16 uses the explicit 640/18 version. Circle placements are uniformly inset to 88%.</text><text x="132" y="144" font-size="13">COMPACT / NATIVE</text><text x="552" y="144" font-size="13">SQUARE / NATIVE</text><text x="947" y="144" font-size="13">CIRCLE / NATIVE</text>${['mono','light','dark'].map((t,i)=>`<text x="32" y="${i*246+245}" font-size="14">${t}</text><text x="285" y="${i*246+350}" font-size="12">Exact 16px PNG ×8</text><text x="552" y="${i*246+350}" font-size="12">64px · 32px · 16px</text><text x="947" y="${i*246+350}" font-size="12">64px · 32px · 16px</text>`).join('')}<text x="32" y="950" font-size="12">Inspect at 100% zoom for native sizes. The enlargement uses nearest-neighbor sampling, with no smoothing or reconstruction.</text></g></svg>`);
await sharp(labels).composite(tiles).png().toFile(path.join(root,'previews/compact-proof.png'));
// Rendering check: final logos fit their transparent canvas with no edge fragment.
for(const theme of ['mono','light','dark']){
  const word=await sharp(await readFile(path.join(root,`wordmark-${theme}.svg`))).resize(1200,null).flatten({background:backgrounds[theme]}).png().toBuffer();
  if(!word.equals(await readFile(path.join(root,`wordmark-${theme}.png`))))throw Error('Wordmark PNG must reproduce its saved SVG');
  for(const stem of ['wordmark','compact','compact-16']){
    const {data,info}=await sharp(await readFile(path.join(root,`${stem}-${theme}.svg`))).resize(stem==='wordmark'?1200:128,null).ensureAlpha().raw().toBuffer({resolveWithObject:true});
    const alpha=(x,y)=>data[(y*info.width+x)*4+3];
    for(let x=0;x<info.width;x++)if(alpha(x,0)||alpha(x,info.height-1))throw Error(`${stem} touches horizontal canvas edge`);
    for(let y=0;y<info.height;y++)if(alpha(0,y)||alpha(info.width-1,y))throw Error(`${stem} touches vertical canvas edge`);
  }
}
for(const [name,width,height] of [['mobile-light',390,640],['mobile-dark',390,640],['desktop-masthead',1440,650],['shared-article-dark',760,420],['favicon-placement',390,106]]){
  const file=path.join(root,`contexts/${name}`);
  const expected=await sharp(await readFile(file+'.svg')).png().toBuffer();
  const png=await readFile(file+'.png');
  const meta=await sharp(png).metadata();
  if(!expected.equals(png) || meta.width!==width || meta.height!==height)throw Error(name+' PNG must reproduce the SVG at native viewport dimensions');
}
console.log('Saved native compact PNGs, avatars and pixel proof. Verified transparent canvas, SVG/PNG equality and native context dimensions.');
