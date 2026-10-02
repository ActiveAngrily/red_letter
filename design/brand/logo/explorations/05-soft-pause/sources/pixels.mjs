import sharp from 'sharp';
import {readFile,writeFile} from 'node:fs/promises';
import {fileURLToPath} from 'node:url';
import path from 'node:path';
const root=path.resolve(path.dirname(fileURLToPath(import.meta.url)),'..');
const bg={mono:'#FFFFFF',light:'#FAF9F6',dark:'#242325'};
const tiles=[];
for(let i=0;i<4;i++){
  const y=176+i*176;
  for(const theme of ['mono','light','dark']){
    const data=await readFile(path.join(root,`iterations/06-compact-${i}-${theme}.svg`));
    for(const [j,size] of [64,32,16].entries()){
      const png=await sharp(data).resize(size,size).flatten({background:bg[theme]}).png().toBuffer();
      await writeFile(path.join(root,`iterations/06-compact-${i}-${theme}-${size}.png`),png);
      if(theme==='mono')tiles.push({input:png,left:[40,155,242][j],top:y+55+64-size});
      if(size===16){
        const large=await sharp(png).resize(128,128,{kernel:'nearest'}).png().toBuffer();
        await writeFile(path.join(root,`iterations/06-compact-${i}-${theme}-16-nearest.png`),large);
        tiles.push({input:large,left:{mono:452,light:628,dark:804}[theme],top:y+30});
      }
    }
  }
}
await sharp(await readFile(path.join(root,'iterations/06-reduction-labels.svg'))).composite(tiles).png().toFile(path.join(root,'iterations/06-reduction.png'));
console.log('Rendered native PNGs and nearest-neighbor proof from saved compact SVGs.');

const compare=[];
for(const [i,stem] of ['iterations/06-compact-1','iterations/06b-compact'].entries()){
  for(const [j,theme] of ['mono','light','dark'].entries()){
    const data=await readFile(path.join(root,`${stem}-${theme}.svg`));
    const png=await sharp(data).resize(16,16).flatten({background:bg[theme]}).png().toBuffer();
    await writeFile(path.join(root,`${stem}-${theme}-16.png`),png);
    const large=await sharp(png).resize(160,160,{kernel:'nearest'}).png().toBuffer();
    compare.push({input:large,left:40+j*220,top:90+i*220},{input:png,left:220+j*220,top:200+i*220});
  }
}
const labels=Buffer.from(`<svg width="760" height="560"><rect width="760" height="560" fill="#FAF9F6"/><g font-family="sans-serif" fill="#242325" font-size="14"><text x="40" y="32">06b / same 650/14 footprint, reduce the opening from 3.2 to 2.9</text><text x="40" y="66">3.2 gap / carried</text><text x="40" y="286">2.9 gap / refined</text><text x="40" y="530">16px native PNG beside the identical raster enlarged 10× / mono · light · dark</text></g></svg>`);
await sharp(labels).composite(compare).png().toFile(path.join(root,'iterations/06b-small-decision.png'));

const reviewed=[];
for(let i=0;i<3;i++){
  for(const [j,theme] of ['mono','light','dark'].entries()){
    const data=await readFile(path.join(root,`iterations/06c-compact-${i}-${theme}.svg`));
    const png=await sharp(data).resize(16,16).flatten({background:bg[theme]}).png().toBuffer();
    await writeFile(path.join(root,`iterations/06c-compact-${i}-${theme}-16.png`),png);
    const large=await sharp(png).resize(160,160,{kernel:'nearest'}).png().toBuffer();
    reviewed.push({input:large,left:40+j*220,top:90+i*230},{input:png,left:220+j*220,top:200+i*230});
  }
}
const reviewedLabels=Buffer.from(`<svg width="780" height="815"><rect width="780" height="815" fill="#FAF9F6"/><g font-family="sans-serif" fill="#242325" font-size="14"><text x="40" y="32">06c / compensate the cut for the actual font outline</text><text x="40" y="66">650/14, same cut coordinates — terminal too large</text><text x="40" y="296">650/14, cut moved with the wider shoulder</text><text x="40" y="526">640/18, modest weight gain, related shoulder proportions</text><text x="40" y="795">Native 16px beside the same PNG enlarged 10× / mono · light · dark</text></g></svg>`);
await sharp(reviewedLabels).composite(reviewed).png().toFile(path.join(root,'iterations/06c-proportions.png'));

const critique=[];
for(let i=0;i<3;i++){
  const raw=await readFile(path.join(root,`iterations/08-${i}-mono.svg`));
  const png=await sharp(raw).resize(160,null).flatten({background:'#FFFFFF'}).png().toBuffer();
  const meta=await sharp(png).metadata();
  await writeFile(path.join(root,`iterations/08-${i}-mono-160.png`),png);
  const crop=await sharp(png).extract({left:0,top:0,width:24,height:meta.height}).png().toBuffer();
  const large=await sharp(crop).resize(240,meta.height*10,{kernel:'nearest'}).png().toBuffer();
  await writeFile(path.join(root,`iterations/08-${i}-initial-nearest.png`),large);
  critique.push({input:large,left:40+i*426,top:445});
}
await sharp(await readFile(path.join(root,'iterations/08-critique-labels.svg'))).composite(critique).png().toFile(path.join(root,'iterations/08-final-critique.png'));

const clearance=[];
for(const [i,stem] of ['iterations/09-before-circle','contexts/avatar-circle-16'].entries()){
  for(const [j,theme] of ['mono','light','dark'].entries()){
    const raw=await readFile(path.join(root,`${stem}-${theme}.svg`));
    const png=await sharp(raw).resize(16,16).png().toBuffer();
    const enlarged=await sharp(png).resize(160,160,{kernel:'nearest'}).png().toBuffer();
    clearance.push({input:enlarged,left:40+i*550+j*170,top:216},{input:png,left:40+i*550+j*170,top:395});
  }
}
await sharp(await readFile(path.join(root,'iterations/09-clearance-labels.svg'))).composite(clearance).png().toFile(path.join(root,'iterations/09-avatar-clearance.png'));
