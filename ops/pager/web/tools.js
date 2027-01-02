import { icon } from './icons.js';

const escapeHTML = value => String(value ?? '').replace(/[&<>"']/g, c => ({'&':'&amp;','<':'&lt;','>':'&gt;','"':'&quot;',"'":'&#39;'}[c]));
const stringify = value => value == null ? 'NULL' : typeof value === 'object' ? JSON.stringify(value) : String(value);
const fmt = value => typeof value === 'number' ? value.toLocaleString() : '—';
const sql = {tables:[],selected:new Set(),search:'',query:'',result:null,history:[],busy:false,error:'',tab:'results'};
const terminal = {target:'azure',command:'',history:[],busy:false,error:''};
let csrf;
async function api(path, body) {
  const init = {cache:'no-store'};
  if (body !== undefined) {
    if (!csrf) {
      const response = await window.pagerFetch('/api/session', init);
      const wrapper = await response.json().catch(()=>({}));
      if (!response.ok) throw new Error(wrapper.error || 'Pager session unavailable.');
      csrf=wrapper.data?.csrfToken;
    }
    Object.assign(init,{method:'POST',headers:{'Content-Type':'application/json','X-Pager-CSRF':csrf},body:JSON.stringify(body)});
  }
  const response=await window.pagerFetch(path,init);
  const wrapper=await response.json().catch(()=>({}));
  if(!response.ok)throw new Error(wrapper.error||'Request failed. Check the Pager session and retry.');
  return wrapper.data;
}

function sqlMarkup() {
  return `<div class="tools-workspace sql-workspace"><div class="tool-context"><div class="tool-connection">${icon('SQL Editor',19)}<div><strong>Newsroom data</strong><small>SQLite workspace · bounded table rows over SSH</small></div></div><div class="tool-bounds"><span>Read-only</span><span id="sql-limits">Loading limits…</span></div></div>
    <div class="sql-grid panel"><aside class="catalog-pane" aria-label="Available tables"><div class="tool-pane-heading"><h2>Data explorer</h2><button class="icon-button" id="tables-refresh" aria-label="Refresh tables" title="Refresh tables">${icon('refresh')}</button></div><div class="catalog-search">${icon('search')}<input id="table-search" type="search" placeholder="Find a table" aria-label="Find a table"></div><div id="schema-tables" class="schema-tables"><div class="loading">Loading tables</div></div><div class="catalog-footer" id="selected-tables"></div></aside>
      <div class="sql-main"><div class="query-tabs"><div class="query-tab">${icon('SQL Editor',14)} Query</div><button class="button-quiet" id="clear-query" title="Clear editor">New query</button></div><div class="query-toolbar"><button class="button-primary" id="run-query">${icon('play',14)} Run</button><span class="tool-shortcut"><kbd>⌘↵</kbd></span><span class="tool-toolbar-spacer"></span><button class="button-secondary" id="copy-query">Copy query</button></div>
        <div class="code-editor"><pre id="sql-line-numbers" aria-hidden="true">1</pre><textarea id="query-editor" placeholder="Select a table to begin…" aria-label="SQL query" spellcheck="false" autocapitalize="off" autocorrect="off"></textarea></div><div id="sql-editor-status" class="editor-status"></div>
        <div class="result-tabs" role="tablist" aria-label="Query output"><button data-sql-tab="results" role="tab" aria-selected="true">Results</button><button data-sql-tab="history" role="tab" aria-selected="false">Query history</button></div><div id="query-output" class="query-output"></div>
      </div></div></div>`;
}

function terminalMarkup() {
  return `<div class="tools-workspace"><div class="tool-context"><div class="tool-connection">${icon('Terminal',19)}<div><strong>Command workspace</strong><small>Read-only infrastructure commands</small></div></div><div class="tool-bounds"><span>Local session</span></div></div><div class="terminal-grid"><section class="panel terminal-main"><div class="panelhead"><h2>Terminal</h2><div class="terminal-target"><label for="terminal-target">Target</label><select id="terminal-target"><option value="azure">Workstation Azure CLI</option><option value="ssh">Newsroom VPS · SSH</option><option value="remote-azure">Azure CLI on VPS</option></select></div><button class="button-secondary" id="terminal-clear">Clear</button></div><div id="terminal-output" class="terminal-output" role="log" aria-label="Command output"></div><form id="terminal-form"><span class="terminal-prompt" aria-hidden="true">$</span><input id="terminal-command" autocomplete="off" spellcheck="false" aria-label="Command" placeholder="az vm list"><button class="button-primary" id="terminal-run" type="submit">${icon('play',13)} Run</button></form><div id="terminal-status" class="editor-status"></div></section>
    <section class="panel terminal-guide"><div class="panelhead"><h2>Available commands</h2></div><div id="terminal-commands" class="terminal-command-list"></div><div class="panel-footer"><span>For interactive or privileged administration, use <code>red-letter-pager vm shell</code> in Terminal.</span></div></section></div></div>`;
}
export function renderTools(page) { return page==='SQL Editor'?sqlMarkup():terminalMarkup(); }

function lineNumbers(editor,gutter) {
  const update=()=>{gutter.textContent=Array.from({length:editor.value.split('\n').length},(_,i)=>String(i+1)).join('\n');gutter.scrollTop=editor.scrollTop;};
  editor.addEventListener('input',update);editor.addEventListener('scroll',()=>{gutter.scrollTop=editor.scrollTop;});update();
  return update;
}
const saveClipboard = value => navigator.clipboard?.writeText(value).catch(()=>{});
function downloadCSV(result) {
  const cell = value => { let text = stringify(value); if(/^[=+\-@\t\r]/.test(text))text="'"+text; return '"'+text.replaceAll('"','""')+'"'; };
  const csv = [result.columns.map(cell).join(','),...result.rows.map(row=>row.map(cell).join(','))].join('\n');
  const url=URL.createObjectURL(new Blob([csv],{type:'text/csv;charset=utf-8'}));const a=document.createElement('a');a.href=url;a.download='pager-query-results.csv';a.click();setTimeout(()=>URL.revokeObjectURL(url),1000);
}

function bindSQL(root) {
  const find=selector=>root.querySelector(selector);
  const editor=find('#query-editor'), output=find('#query-output'), tableContainer=find('#schema-tables');
  if(!editor)return;
  editor.value=sql.query;find('#table-search').value=sql.search;
  const updateNumbers=lineNumbers(editor,find('#sql-line-numbers'));
  const setQuery=value=>{sql.query=value;editor.value=value;updateNumbers();};
  const selectTable=table=>{
    if(!sql.selected.has(table)&&sql.selected.size>=6){sql.error='Select up to six tables for each query.';updateStatus();return;}
    sql.selected.add(table);
    setQuery(`SELECT *\nFROM ${table}\nLIMIT 25;`);
    drawTables();sql.error='';updateStatus();editor.focus();
  };
  function drawTables() {
    const filtered=sql.tables.filter(table=>table.toLowerCase().includes(sql.search.toLowerCase()));
    tableContainer.innerHTML=filtered.length?filtered.map(table=>`<div class="catalog-row"><label title="Include ${escapeHTML(table)}"><input type="checkbox" data-table-select="${escapeHTML(table)}" ${sql.selected.has(table)?'checked':''}></label><button data-table-open="${escapeHTML(table)}" title="Create SELECT query for ${escapeHTML(table)}">${icon('SQL Editor',13)}<span>${escapeHTML(table)}</span></button></div>`).join(''):'<div class="empty-state">No matching tables.</div>';
    find('#selected-tables').textContent=`${sql.selected.size} of 6 tables selected`;
  }
  async function loadTables() {
    find('#tables-refresh').disabled=true;
    try {
      const result=await api('/api/sql/tables');sql.tables=result.tables||[];
      for(const table of sql.selected)if(!sql.tables.includes(table))sql.selected.delete(table);
      if(!sql.query&&sql.tables.length){const initial=sql.tables.includes('newsroom_jobs')?'newsroom_jobs':sql.tables[0];sql.selected.add(initial);setQuery(`SELECT *\nFROM ${initial}\nLIMIT 25;`);}
      if(!root.contains(editor))return;
      find('#sql-limits').textContent=`Up to ${fmt(result.rowLimit)} rows per table`;
      drawTables();updateStatus();
    } catch(error){if(root.contains(editor)){tableContainer.innerHTML=`<div class="empty-state">${escapeHTML(error.message)}</div>`;find('#sql-limits').textContent='Table registry unavailable';}}
    finally{if(root.contains(editor))find('#tables-refresh').disabled=false;}
  }
  function updateStatus(){find('#sql-editor-status').textContent=sql.error|| (sql.busy?'Fetching selected tables and running query…':'SQLite SELECT or WITH · samples are bounded and refreshed each run');find('#sql-editor-status').classList.toggle('tool-error',Boolean(sql.error));find('#run-query').disabled=sql.busy||!sql.selected.size;editor.readOnly=sql.busy;}
  function drawOutput() {
    for(const tab of root.querySelectorAll('[data-sql-tab]'))tab.setAttribute('aria-selected',String(tab.dataset.sqlTab===sql.tab));
    if(sql.tab==='history') {
      output.innerHTML=sql.history.length?`<div class="table-scroll"><table class="data-table"><thead><tr><th>Query</th><th>Status</th><th>Duration</th><th>Rows</th><th>Started</th></tr></thead><tbody>${sql.history.map((entry,i)=>`<tr><td><button class="query-history-button" data-history-index="${i}" title="Restore query">${escapeHTML(entry.query.replace(/\s+/g,' ').slice(0,120))}</button></td><td><span class="status-pill" data-tone="${entry.error?'bad':'good'}">${entry.error?'Failed':'Succeeded'}</span></td><td>${fmt(entry.seconds)}s</td><td>${entry.error?'—':fmt(entry.rows)}</td><td>${escapeHTML(entry.time)}</td></tr>`).join('')}</tbody></table></div>`:'<div class="empty-state">Run a query to see its execution history.</div>';
      return;
    }
    if(sql.busy){output.innerHTML='<div class="loading">Loading table samples from the SSH gateway</div>';return;}
    if(sql.error&&!sql.result){output.innerHTML=`<div class="empty-state">${escapeHTML(sql.error)}</div>`;return;}
    const result=sql.result;if(!result){output.innerHTML='<div class="empty-state">Run a query to view results here.</div>';return;}
    const sampled=Object.entries(result.source?.loaded||{}).map(([name,info])=>`${name}: ${fmt(info.rows)}${info.more?' sampled':''}`).join(' · ');
    output.innerHTML=`<div class="result-toolbar"><span><strong>${fmt(result.rows.length)} rows</strong>${result.truncated?' · result limited':''}</span><input id="result-filter" type="search" placeholder="Filter results" aria-label="Filter query results"><button class="button-secondary" id="download-results">${icon('download',14)} CSV</button></div><div class="table-scroll query-results"><table class="data-table"><thead><tr><th class="num row-number">#</th>${result.columns.map(column=>`<th>${escapeHTML(column)}</th>`).join('')}</tr></thead><tbody id="result-rows"></tbody></table></div><div class="panel-footer">${escapeHTML(sampled||'Sampled data')} · SQLite</div>`;
    const renderRows=()=>{const filter=(find('#result-filter').value||'').toLowerCase();find('#result-rows').innerHTML=result.rows.map((row,index)=>({row,index})).filter(({row})=>!filter||row.some(value=>stringify(value).toLowerCase().includes(filter))).map(({row,index})=>`<tr><td class="num row-number">${index+1}</td>${row.map(value=>`<td class="query-cell ${value==null?'null-cell':''}" title="${escapeHTML(stringify(value))}">${escapeHTML(stringify(value))}</td>`).join('')}</tr>`).join('');};
    find('#result-filter').oninput=renderRows;find('#download-results').onclick=()=>downloadCSV(result);renderRows();
  }
  async function run() {
    if(sql.busy||!sql.selected.size||!editor.value.trim())return;
    sql.query=editor.value;const query=sql.query, tables=[...sql.selected], started=Date.now();sql.busy=true;sql.error='';sql.result=null;sql.tab='results';updateStatus();drawOutput();
    try {sql.result=await api('/api/sql',{query,tables});}
    catch(error){sql.error=error.message;}
    finally {sql.busy=false;sql.history.unshift({query,tables,seconds:Math.round((Date.now()-started)/100)/10,rows:sql.result?.rows.length,error:sql.error,time:new Date(started).toLocaleTimeString()});sql.history=sql.history.slice(0,25);if(root.contains(editor)){updateStatus();drawOutput();}}
  }
  editor.addEventListener('input',()=>{sql.query=editor.value;});
  editor.onkeydown=event=>{if((event.metaKey||event.ctrlKey)&&event.key==='Enter'){event.preventDefault();run();}else if(event.key==='Tab'){event.preventDefault();const start=editor.selectionStart;editor.setRangeText('  ',start,editor.selectionEnd,'end');sql.query=editor.value;updateNumbers();}};
  find('#table-search').oninput=event=>{sql.search=event.target.value;drawTables();};
  tableContainer.addEventListener('change',event=>{const target=event.target.closest('[data-table-select]');if(!target)return;const table=target.dataset.tableSelect;if(target.checked){if(sql.selected.size>=6){target.checked=false;sql.error='Select up to six tables.';}else sql.selected.add(table);}else sql.selected.delete(table);drawTables();updateStatus();});
  tableContainer.addEventListener('click',event=>{const button=event.target.closest('[data-table-open]');if(button)selectTable(button.dataset.tableOpen);});
  find('#tables-refresh').onclick=loadTables;
  find('#run-query').onclick=run;
  find('#copy-query').onclick=()=>saveClipboard(editor.value);
  find('#clear-query').onclick=()=>{if(sql.busy)return;setQuery('');sql.result=null;sql.error='';sql.tab='results';updateStatus();drawOutput();editor.focus();};
  for(const tab of root.querySelectorAll('[data-sql-tab]'))tab.onclick=()=>{sql.tab=tab.dataset.sqlTab;drawOutput();};
  output.addEventListener('click',event=>{const button=event.target.closest('[data-history-index]');if(!button||sql.busy)return;const entry=sql.history[Number(button.dataset.historyIndex)];if(entry){sql.selected=new Set(entry.tables);setQuery(entry.query);sql.error='';drawTables();updateStatus();editor.focus();}});
  if(sql.tables.length){drawTables();find('#sql-limits').textContent='Up to 100 rows per table';}else loadTables();
  updateStatus();drawOutput();
}

function bindTerminal(root, workspace) {
  const find=selector=>root.querySelector(selector), output=find('#terminal-output'), input=find('#terminal-command'), target=find('#terminal-target');
  if(!input)return;
  let capabilities=workspace.terminal||{};
  target.value=terminal.target;input.value=terminal.command;
  const defaults={azure:['az account show','az vm list','az group list','az resource list','az --version'],ssh:['uptime','hostname','df -h','free -h','docker ps','release status','backup status','watchdog status'],'remote-azure':['az --version','az account show','az vm list','az group list']};
  function drawCommands(){const list=terminal.target==='ssh'?(capabilities.sshCommands||defaults.ssh):[...new Set(['az --version',...(capabilities.azureCommands||defaults[terminal.target])])];find('#terminal-commands').innerHTML=list.map(command=>`<button class="terminal-command-option" data-command="${escapeHTML(command)}"><code>${escapeHTML(command)}</code>${icon('arrow',13)}</button>`).join('');}
  function drawOutput(){output.innerHTML=terminal.history.length?terminal.history.map(entry=>`<div class="terminal-entry"><div class="terminal-entry-header"><span>${escapeHTML(entry.target)} <span class="terminal-prompt">$</span> ${escapeHTML(entry.command)}</span><small>${entry.pending?'Running':entry.error?'Failed':`Exit ${entry.result?.exitCode ?? '—'}`}</small></div>${entry.pending?'<div class="terminal-pending">Executing command…</div>':entry.error?`<pre class="stderr">${escapeHTML(entry.error)}</pre>`:`<pre>${escapeHTML(entry.result?.stdout||'')}${entry.result?.truncated?'\n[Output truncated]':''}</pre>${entry.result?.stderr?`<pre class="stderr">${escapeHTML(entry.result.stderr)}</pre>`:''}`}</div>`).join(''):'<div class="terminal-empty">Select a target and run an available command.</div>';output.scrollTop=output.scrollHeight;find('#terminal-run').disabled=terminal.busy;target.disabled=terminal.busy;find('#terminal-status').textContent=terminal.busy?'Executing read-only command…':'Read-only commands · output limited';}
  async function run(event){event.preventDefault();if(terminal.busy||!input.value.trim())return;const entry={target:terminal.target,command:input.value.trim(),pending:true};terminal.command=input.value;terminal.history.push(entry);terminal.busy=true;drawOutput();try{entry.result=await api('/api/terminal',{target:entry.target,command:entry.command});}catch(error){entry.error=error.message;}finally{entry.pending=false;terminal.busy=false;terminal.history=terminal.history.slice(-25);if(root.contains(input)){drawOutput();input.focus();}}}
  target.onchange=()=>{terminal.target=target.value;terminal.command='';input.value='';input.placeholder=defaults[terminal.target][0];drawCommands();};
  input.oninput=()=>{terminal.command=input.value;};input.onkeydown=event=>{if(event.key==='ArrowUp'&&!terminal.busy){const previous=[...terminal.history].reverse().find(entry=>entry.target===terminal.target);if(previous){event.preventDefault();input.value=previous.command;terminal.command=input.value;}}};
  find('#terminal-form').onsubmit=run;
  find('#terminal-clear').onclick=()=>{if(!terminal.busy){terminal.history=[];drawOutput();}};
  find('#terminal-commands').onclick=event=>{const button=event.target.closest('[data-command]');if(button){input.value=button.dataset.command;terminal.command=input.value;input.focus();}};
  drawCommands();drawOutput();
  if(!workspace.terminal)api('/api/workspace').then(value=>{capabilities=value.terminal||{};if(root.contains(input))drawCommands();}).catch(()=>{});
}
export function bindTools(root,page,workspace){if(page==='SQL Editor')bindSQL(root);else bindTerminal(root,workspace);}
