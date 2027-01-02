import {escapeHTML} from './icons.js';

const keywords = new Set('SELECT FROM WHERE AS JOIN LEFT RIGHT INNER OUTER CROSS ON GROUP BY HAVING ORDER ASC DESC LIMIT OFFSET DISTINCT WITH RECURSIVE UNION ALL INTERSECT EXCEPT AND OR NOT IN IS NULL TRUE FALSE CASE WHEN THEN ELSE END BETWEEN LIKE GLOB EXISTS OVER PARTITION ROWS RANGE COLLATE CAST WINDOW FILTER ASC DESC NULLS FIRST LAST'.split(' '));
const clause = new Set(['SELECT','FROM','WHERE','JOIN','LEFT','RIGHT','INNER','CROSS','GROUP','HAVING','ORDER','LIMIT','OFFSET','UNION','INTERSECT','EXCEPT','WITH']);
const tokens = sql => [...sql.matchAll(/--[^\n]*|\/\*[\s\S]*?(?:\*\/|$)|'(?:''|[^'])*(?:'|$)|"(?:""|[^"])*(?:"|$)|`[^`]*(?:`|$)|\[[^\]]*(?:\]|$)|\b\d+(?:\.\d+)?\b|[A-Za-z_][\w$]*|\s+|./g)];
const word = token => /^[A-Za-z_][\w$]*$/.test(token);
const completionToken = text => text.match(/[A-Za-z_][\w$]*$/)?.[0] || '';
function nearKeyword(a, b) {
  if (a.length < 3 || Math.abs(a.length-b.length)>1)return false;
  for(let i=0;i<a.length;i++){
    if(a.slice(0,i)+a.slice(i+1)===b)return true;
    if(i+1<a.length&&a.slice(0,i)+a[i+1]+a[i]+a.slice(i+2)===b)return true;
  }
  for(let i=0;i<b.length;i++)if(b.slice(0,i)+b.slice(i+1)===a)return true;
  return a.length===b.length&&[...a].filter((char,i)=>char!==b[i]).length===1;
}
export function highlightSQL(sql, functions) {
  const fn=new Set(functions.map(value=>value.toUpperCase()));
  return tokens(sql).map(([token])=>{
    const upper=token.toUpperCase();
    const type=token.startsWith('--')||token.startsWith('/*')?'comment':token.startsWith("'")?'string':keywords.has(upper)?'keyword':/^\d/.test(token)?'number':fn.has(upper)?'function':'';
    return type?`<span class="sql-token-${type}">${escapeHTML(token)}</span>`:escapeHTML(token);
  }).join('')+'\n';
}
export function formatSQL(sql) {
  const list=tokens(sql);
  let output='', depth=0, previous='', pendingSpace=false;
  for(const [raw] of list){
    if(/^\s+$/.test(raw)){pendingSpace=true;continue;}
    const upper=raw.toUpperCase(), token=word(raw)&&keywords.has(upper)?upper:raw;
    // Preserve quoted literals, identifiers, comments, operators, and nesting.
    const breakClause=depth===0&&clause.has(upper)&&!['LEFT','RIGHT','INNER','CROSS'].includes(previous)&&output.trim();
    if(breakClause)output=output.trimEnd()+'\n';
    else if(pendingSpace&&!output.endsWith('\n')&&output)output+=' ';
    output+=token;
    if(raw.startsWith('--'))output+='\n';
    if(raw==='(')depth++;
    if(raw===')')depth=Math.max(0,depth-1);
    previous=upper;pendingSpace=false;
  }
  return output.trim();
}
export function completions(sql, cursor, tables, schemas, functions, force=false) {
  const before=sql.slice(0,cursor), prefix=completionToken(before), start=cursor-prefix.length;
  const spans=tokens(before);
  const tail=spans.at(-1)?.[0]||'';
  if(tail.startsWith("'")||tail.startsWith('--')||tail.startsWith('/*')||tail.startsWith('"'))return [];
  if(!force&&!prefix)return [];
  const needsTable=/\b(?:FROM|JOIN)\s+$/i.test(before.slice(0,start));
  const columns=[...new Set(Object.values(schemas).flat())];
  const choices=needsTable?tables.map(value=>({value,kind:'Table'})):[
    ...columns.map(value=>({value,kind:'Column'})),...tables.map(value=>({value,kind:'Table'})),
    ...[...keywords].map(value=>({value,kind:'Keyword'})),...functions.map(value=>({value:value.toUpperCase(),kind:'Function'}))];
  const q=prefix.toLowerCase();
  const seen=new Set();
  let matches=choices.filter(item=>item.value.toLowerCase().startsWith(q)&&!seen.has(item.value.toLowerCase())&&seen.add(item.value.toLowerCase()));
  if(!matches.length&&!needsTable)matches=choices.filter(item=>item.kind==='Keyword'&&nearKeyword(q,item.value.toLowerCase())).map(item=>({...item,kind:'Suggested correction'}));
  return matches.sort((a,b)=>a.value.length-b.value.length||a.value.localeCompare(b.value)).slice(0,9).map(item=>({...item,start,end:cursor}));
}
export function bindCodeEditor({editor,highlight,gutter,menu,lint,api,context,onEdit,onLint}) {
  let choices=[], active=0, timer, generation=0;
  function dismiss(){choices=[];menu.hidden=true;editor.setAttribute('aria-expanded','false');editor.removeAttribute('aria-activedescendant');}
  function draw(){
    highlight.innerHTML=highlightSQL(editor.value,context().functions);
    gutter.textContent=editor.value.split('\n').map((_,i)=>i+1).join('\n');
    highlight.scrollTop=editor.scrollTop;highlight.scrollLeft=editor.scrollLeft;gutter.scrollTop=editor.scrollTop;
  }
  function validate(){
    clearTimeout(timer);const token=++generation; const query=editor.value;
    onLint?.(null);
    const {schemas,waiting}=context();
    if(!query.trim()){lint.textContent='Enter a query';lint.dataset.state='idle';return;}
    if(waiting){lint.textContent='Loading table schema…';lint.dataset.state='idle';return;}
    lint.textContent='Checking SQL…';lint.dataset.state='idle';
    timer=setTimeout(async()=>{
      try{
        const result=await api('/api/sql/lint',{query,schemas});
        if(token!==generation)return;
        lint.textContent=result.message;lint.dataset.state=result.valid?'valid':'error';onLint?.(result);
      }catch(error){if(token===generation){lint.textContent='Lint unavailable · you can still run the query';lint.dataset.state='idle';}}
    },450);
  }
  function show(force=false){
    if(editor.selectionStart!==editor.selectionEnd)return dismiss();
    const c=context();
    choices=completions(editor.value,editor.selectionStart,c.tables,c.schemas,c.functions,force);
    if(!choices.length)return dismiss();
    active=0;menu.hidden=false;editor.setAttribute('aria-expanded','true');
    redraw();positionMenu();
  }
  function positionMenu(){
    const lines=editor.value.slice(0,editor.selectionStart).split('\n');
    const line=lines.at(-1).replaceAll('\t','  ');
    const style=getComputedStyle(editor), measure=document.createElement('canvas').getContext('2d');
    measure.font=style.font;
    const rowHeight=parseFloat(style.lineHeight)||20;
    const cursorX=parseFloat(style.paddingLeft)+measure.measureText(line).width-editor.scrollLeft;
    const cursorY=parseFloat(style.paddingTop)+lines.length*rowHeight-editor.scrollTop;
    menu.style.left=Math.max(8,Math.min(cursorX,editor.clientWidth-menu.offsetWidth-8))+'px';
    const below=editor.clientHeight-cursorY;
    menu.style.top=Math.max(3,below>menu.offsetHeight+6?cursorY:cursorY-rowHeight-menu.offsetHeight)+'px';
  }
  function redraw(){
    menu.innerHTML=choices.map((item,i)=>`<button id="sql-suggestion-${i}" role="option" type="button" data-completion="${i}" aria-selected="${i===active}"><code>${escapeHTML(item.value)}</code><span>${escapeHTML(item.kind)}</span></button>`).join('');
    editor.setAttribute('aria-activedescendant','sql-suggestion-'+active);
  }
  function apply(index){
    const item=choices[index];if(!item)return;
    editor.setRangeText(item.value,item.start,item.end,'end');
    dismiss();draw();validate();onEdit?.(item);editor.focus();
  }
  editor.addEventListener('input',event=>{draw();validate();show();onEdit?.();});
  editor.addEventListener('scroll',()=>{draw();if(!menu.hidden)positionMenu();});
  editor.addEventListener('blur',()=>setTimeout(()=>{if(!menu.contains(document.activeElement))dismiss();},100));
  menu.onmousedown=event=>event.preventDefault();
  menu.onclick=event=>{const option=event.target.closest('[data-completion]');if(option)apply(Number(option.dataset.completion));};
  editor.addEventListener('keydown', event=>{
    if(editor.readOnly)return;
    if(event.ctrlKey&&event.code==='Space'){event.preventDefault();event.stopImmediatePropagation();show(true);return;}
    if(!menu.hidden&&['ArrowUp','ArrowDown','Tab','Enter','Escape'].includes(event.key)&&!event.metaKey&&!event.ctrlKey){
      event.preventDefault();event.stopImmediatePropagation();
      if(event.key==='Escape')dismiss();
      else if(event.key==='ArrowUp'||event.key==='ArrowDown'){active=(active+(event.key==='ArrowUp'?-1:1)+choices.length)%choices.length;redraw();}
      else apply(active);
      return;
    }
    if(event.key===' '&&editor.selectionStart===editor.selectionEnd){
      const before=editor.value.slice(0,editor.selectionStart), token=completionToken(before);
      const tail=tokens(before).at(-1)?.[0];
      if(token&&tail===token&&keywords.has(token.toUpperCase())&&token!==token.toUpperCase()){
        event.preventDefault();
        editor.setRangeText(token.toUpperCase()+' ',editor.selectionStart-token.length,editor.selectionEnd,'end');
        dismiss();draw();validate();onEdit?.();
      }
    }
  },true);
  return {refresh(){dismiss();draw();validate();},format(){editor.value=formatSQL(editor.value);dismiss();draw();validate();editor.focus();}};
}
