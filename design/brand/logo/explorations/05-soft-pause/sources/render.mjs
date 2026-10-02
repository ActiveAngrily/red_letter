// Every PNG begins with the saved outlined SVG. No rebuilt raster lettering.
import sharp from 'sharp';
import {readFile, readdir} from 'node:fs/promises';
import path from 'node:path';
import {fileURLToPath} from 'node:url';
const root=path.resolve(path.dirname(fileURLToPath(import.meta.url)),'..');
const backgrounds={mono:'#FFFFFF',light:'#FAF9F6',dark:'#242325'};
const targets=process.argv.slice(2);
async function walk(dir){
  for(const d of await readdir(dir,{withFileTypes:true})){
    const file=path.join(dir,d.name);
    if(d.isDirectory() && !['fonts','sources','originals'].includes(d.name))await walk(file);
    else if(d.name.endsWith('.svg') && !d.name.includes('editable') && (!targets.length || targets.some(t=>file.includes(t)))){
      const raw=await readFile(file);
      let drawing=sharp(raw);
      if(/-(mono|light|dark)\.svg$/.test(file) && !file.includes('compact') && !file.includes(`${path.sep}contexts${path.sep}`)){
        const theme=file.match(/-(mono|light|dark)\.svg$/)[1];
        drawing=drawing.resize(1200,null).flatten({background:backgrounds[theme]});
      }
      try{await drawing.png().toFile(file.replace('.svg','.png'));}catch(error){throw new Error(file+': '+error.message);}
    }
  }
}
await walk(root);
console.log('Rendered saved SVG artwork'+(targets.length?' matching '+targets.join(', '):''));
