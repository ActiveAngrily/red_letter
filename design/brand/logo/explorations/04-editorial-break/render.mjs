// Raster previews always come from the delivered outlined SVGs.
import sharp from 'sharp';
import {readFile, writeFile, readdir} from 'node:fs/promises';
import {fileURLToPath} from 'node:url';
import path from 'node:path';
const root=path.dirname(fileURLToPath(import.meta.url));
const backgrounds={light:'#FAF9F6',dark:'#242325',mono:'#FFFFFF'};
for(const file of (await readdir(root)).filter(f=>f.endsWith('.svg')&&!f.includes('editable'))){
  const data=await readFile(path.join(root,file));
  if(/-icon/.test(file)) continue;
  const logo=file.match(/^(0[1-4])-(light|dark|mono)\.svg$/);
  let drawing=sharp(data);
  if(logo) drawing=drawing.resize(1200,null).flatten({background:backgrounds[logo[2]]});
  await drawing.png().toFile(path.join(root,file.replace('.svg','.png')));
}
const tiles=[];
for(let n=1;n<=4;n++){
  const key=String(n).padStart(2,'0');
  for(const [t,theme] of ['light','dark','mono'].entries()){
    const y=(n-1)*252+t*76+82;
    tiles.push({input:Buffer.from(`<svg width="550" height="76"><rect width="550" height="76" fill="${backgrounds[theme]}"/></svg>`),left:0,top:y});
    for(const [i,size] of [64,32,16].entries()){
      const source=path.join(root,`${key}-icon${size===16?'-16':''}-${theme}.svg`);
      const png=await sharp(await readFile(source)).resize(size,size).png().toBuffer();
      await writeFile(path.join(root,`${key}-icon-${theme}-${size}.png`),png);
      tiles.push({input:png,left:[210,342,456][i],top:y+Math.round((76-size)/2)});
      if(size===16) tiles.push({input:await sharp(png).flatten({background:backgrounds[theme]}).resize(96,96,{kernel:'nearest'}).png().toBuffer(),left:600+t*124,top:(n-1)*252+112});
    }
  }
}
const labels=Buffer.from(`<svg width="1000" height="1140"><style>text{font-family:sans-serif;font-size:12px}</style><g fill="#242325"><text x="20" y="28" font-size="18">Compact marks / native pixels and enlarged 16px rasters</text><text x="210" y="54">64px</text><text x="342" y="54">32px</text><text x="456" y="54">16px</text><text x="600" y="54">16px × 6 / light · dark · mono</text>${['Open Joint','Soft Pause','Stepped Edition','Counterpoint'].map((name,i)=>`<text x="20" y="${i*252+110}" fill="#A32846">0${i+1} / ${name}</text><text x="20" y="${i*252+135}">Light</text><text x="20" y="${i*252+202}" fill="#FFDDDD">Dark</text><text x="20" y="${i*252+278}">One color</text>`).join('')}<text x="20" y="1121">16px variants use the documented optical simplification. View the first three columns at 100% zoom.</text></g></svg>`);
await sharp({create:{width:1000,height:1140,channels:4,background:'#EEECE8'}}).composite([...tiles,{input:labels,left:0,top:0}]).png().toFile(path.join(root,'small-size-proof.png'));
console.log('Rendered comparison, four boards, context previews, all theme PNGs, and 36 native-size compact PNGs.');
