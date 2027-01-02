import { icon, escapeHTML } from './icons.js';
import { bindCodeEditor } from './sql_editor.js';

const stringify = value => value == null ? 'NULL' : typeof value === 'object' ? JSON.stringify(value) : String(value);
const fmt = value => typeof value === 'number' ? value.toLocaleString() : '—';
const api = window.pagerJSON;
const connected = () => window.dispatchEvent(new Event('pager-ssh-connected'));

function sqlMarkup() {
  return `<div class="tools-workspace sql-workspace"><div class="sql-grid panel"><aside class="catalog-pane" aria-label="Available tables"><div class="tool-pane-heading"><h2>Catalog</h2><button class="icon-button" id="tables-refresh" aria-label="Refresh tables" title="Refresh tables">${icon('refresh')}</button></div><div class="catalog-search">${icon('search')}<input id="table-search" type="search" placeholder="Find a table" aria-label="Find a table"></div><div id="schema-tables" class="schema-tables"><div class="loading">Loading tables</div></div><div class="catalog-footer" id="selected-tables"></div></aside>
      <div class="sql-main"><div class="query-tabs"><div class="query-tab-list" id="query-tab-list" role="tablist" aria-label="Open queries"></div><button class="button-quiet" id="clear-query" title="Open another query">+ New query</button></div><div class="query-toolbar"><button class="icon-button" id="catalog-toggle" aria-label="Toggle catalog" aria-expanded="true" title="Toggle catalog">${icon('menu',16)}</button><button class="button-primary" id="run-query">${icon('play',14)} Run</button><span class="tool-shortcut"><kbd>⌘↵</kbd></span><span class="tool-toolbar-spacer"></span><div class="sql-engine"><span class="sql-engine-dot"></span><span>SQLite · Read-only</span><small id="sql-limits">Loading limits…</small></div><button class="button-secondary" id="format-query" title="Format query (⌘⇧F)">Format</button><button class="button-secondary" id="copy-query">Copy query</button></div>
        <div class="code-editor"><pre id="sql-line-numbers" aria-hidden="true">1</pre><div class="code-body"><pre id="sql-highlight" aria-hidden="true"></pre><textarea id="query-editor" wrap="off" placeholder="Select a table to begin…" aria-label="SQL query" aria-autocomplete="list" aria-controls="sql-completions" aria-expanded="false" spellcheck="false" autocapitalize="off" autocorrect="off"></textarea><div id="sql-completions" role="listbox" aria-label="SQL suggestions" hidden></div></div></div><div class="sql-validation"><span id="sql-lint" role="status">Checking SQL</span><span>Ctrl+Space · suggestions</span></div><div id="sql-editor-status" class="editor-status"></div>
        <div class="result-tabs" role="tablist" aria-label="Query output"><button data-sql-tab="results" role="tab" aria-selected="true">Results</button><button data-sql-tab="plan" role="tab" aria-selected="false">Query plan</button><button data-sql-tab="history" role="tab" aria-selected="false">Query history</button></div><div id="query-output" class="query-output"></div>
      </div></div></div>`;
}

function terminalMarkup() {
  return `<div class="tools-workspace terminal-workspace">
    <div class="terminal-grid"><section class="panel terminal-main">
      <div class="panelhead terminal-toolbar"><div class="terminal-target"><label for="terminal-target">Execution target</label><select id="terminal-target"><option value="azure">Workstation · Azure CLI</option><option value="ssh">Newsroom VPS · SSH</option><option value="remote-azure">Newsroom VPS · Azure CLI</option></select></div><span id="terminal-mode" class="access-badge">Checking</span><div class="terminal-actions"><button class="button-secondary" id="terminal-login" hidden>Sign in to Azure</button><button class="button-quiet" id="terminal-reference" aria-expanded="false" aria-controls="terminal-guide">Commands</button><button class="button-quiet" id="terminal-clear">Clear</button></div></div>
      <p id="terminal-access-info" class="terminal-info">Checking workspace permissions…</p><div id="terminal-output" class="terminal-output" role="log" aria-label="Command output"></div>
      <form id="terminal-form"><span class="terminal-prompt" aria-hidden="true">$</span><input id="terminal-command" autocomplete="off" spellcheck="false" aria-label="Command" placeholder="az account show"><button class="button-primary" id="terminal-run" type="submit">${icon('play',13)} Run</button><button class="button-secondary" id="terminal-cancel" type="button" hidden>Cancel</button></form><div id="terminal-status" class="editor-status" role="status"></div>
    </section>
    <aside class="panel terminal-guide" id="terminal-guide" hidden><div class="panelhead"><h2>Command reference</h2><span id="terminal-command-count" class="muted"></span></div><div class="catalog-search">${icon('search')}<input id="terminal-search" type="search" placeholder="Find a command" aria-label="Find a command"></div><div id="terminal-commands" class="terminal-command-list"></div><div id="terminal-help" class="panel-footer"></div></aside></div></div>`;
}
function administrationMarkup() {
  return `<section class="admin-workspace"><div class="panel admin-panel">
    <div class="admin-session-bar"><span id="admin-mode-info" class="muted">Checking permissions…</span><span class="access-badge" id="admin-mode">Checking</span></div>
    <div id="admin-content" class="admin-content"><div class="loading">Loading administration settings</div></div><div id="admin-result" class="editor-status" role="status" hidden></div></div></section>`;
}
export function renderTools(page) {
  if (page==='SQL Editor') return sqlMarkup();
  if (page==='Administration') return administrationMarkup();
  return terminalMarkup();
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
  const sql = {tables: [], functions: [], schemas: {}, loading: new Set(), selected: new Set(), result: null, history: [], busy: false, error: '', tab: 'results', elapsed:null, plan:null};
  let nextTab=2, activeTab=1;
  const queries=[{id:1,query:'',tables:[],result:null,error:'',elapsed:null,tab:'results'}];
  const search = find('#table-search');
  const grid=find('.sql-grid'), catalog=find('#catalog-toggle');
  function setCatalog(open){grid.classList.toggle('catalog-collapsed',!open);catalog.setAttribute('aria-expanded',String(open));}
  const narrowLayout=matchMedia('(max-width:700px)');
  setCatalog(!narrowLayout.matches);
  narrowLayout.addEventListener('change',event=>setCatalog(!event.matches));
  catalog.onclick=()=>setCatalog(grid.classList.contains('catalog-collapsed'));
  const code = bindCodeEditor({editor,highlight:find('#sql-highlight'),gutter:find('#sql-line-numbers'),
    menu:find('#sql-completions'),lint:find('#sql-lint'),api,
    context:()=>({tables:sql.tables,functions:sql.functions,schemas:Object.fromEntries([...sql.selected].filter(table=>sql.schemas[table]).map(table=>[table,sql.schemas[table]])),waiting:sql.loading.size>0}),
    onEdit:item=>{if(item?.kind==='Table'&&select(item.value)){drawTables();updateStatus();code.refresh();}},
    onLint:result=>{sql.plan=result;if(sql.tab==='plan')drawOutput();}});
  function setQuery(value) { editor.value=value;code.refresh(); }
  function rememberQuery() {
    const current=queries.find(item=>item.id===activeTab);
    Object.assign(current,{query:editor.value,tables:[...sql.selected],result:sql.result,error:sql.error,elapsed:sql.elapsed,tab:sql.tab});
  }
  function drawQueryTabs() {
    find('#query-tab-list').innerHTML=queries.map(item=>`<div class="query-tab-wrap" data-active="${item.id===activeTab}"><button type="button" role="tab" aria-selected="${item.id===activeTab}" data-query-tab="${item.id}">${icon('SQL Editor',13)} Query ${item.id}</button>${queries.length>1?`<button type="button" class="icon-button query-close" data-query-close="${item.id}" aria-label="Close Query ${item.id}">${icon('close',12)}</button>`:''}</div>`).join('');
    find('#clear-query').disabled=sql.busy||queries.length>=8;
  }
  function openQuery(id) {
    if(sql.busy||id===activeTab)return;
    rememberQuery();
    const entry=queries.find(item=>item.id===id);if(!entry)return;
    activeTab=id;sql.selected=new Set(entry.tables);sql.result=entry.result;sql.error=entry.error;sql.elapsed=entry.elapsed;sql.tab=entry.tab;
    for(const table of sql.selected)loadSchema(table);
    setQuery(entry.query);drawQueryTabs();drawTables();updateStatus();drawOutput();
    editor.focus();
  }
  async function loadSchema(table) {
    if(sql.schemas[table]||sql.loading.has(table))return;
    sql.loading.add(table);code.refresh();
    try{const result=await api('/api/sql/schema/'+encodeURIComponent(table));sql.schemas[table]=result.columns||[];}
    catch{sql.schemas[table]=[];}
    finally{sql.loading.delete(table);drawTables();code.refresh();}
  }

  function select(table) {
    if (!sql.selected.has(table) && sql.selected.size >= 6) {
      sql.error = 'Select up to six tables for each query.';
      updateStatus();
      return false;
    }
    sql.selected.add(table);
    loadSchema(table);
    sql.error = '';
    return true;
  }
  function selectTable(table) {
    if (!select(table)) return;
    setQuery(`SELECT *\nFROM ${table}\nLIMIT 25;`);
    drawTables();
    updateStatus();
    if (root.isConnected) editor.focus();
  }
  function drawTables() {
    const term = search.value.toLowerCase();
    const filtered = sql.tables.filter(table => table.toLowerCase().includes(term));
    filtered.sort((a,b)=>Number(sql.selected.has(b))-Number(sql.selected.has(a)));
    tableContainer.innerHTML=filtered.length?filtered.map(table=>`<div class="catalog-row"><label title="Include ${escapeHTML(table)}"><input type="checkbox" data-table-select="${escapeHTML(table)}" ${sql.selected.has(table)?'checked':''}></label><button data-table-open="${escapeHTML(table)}" title="Create SELECT query for ${escapeHTML(table)}">${icon('SQL Editor',13)}<span>${escapeHTML(table)}</span></button></div>${sql.selected.has(table)&&sql.schemas[table]?.length?`<div class="catalog-columns">${sql.schemas[table].map(column=>`<button type="button" data-column="${escapeHTML(column)}" title="Insert column">${escapeHTML(column)}</button>`).join('')}</div>`:''}`).join(''):'<div class="empty-state">No matching tables.</div>';
    find('#selected-tables').textContent=`${fmt(sql.tables.length)} tables · ${sql.selected.size} selected (max 6)`;
  }
  async function loadTables() {
    const refresh = find('#tables-refresh');
    refresh.disabled = true;
    try {
      const result = await api('/api/sql/tables');
      connected();
      sql.tables = result.tables || [];
      sql.functions = result.functions || [];
      for (const table of sql.selected) {
        if (!sql.tables.includes(table)) sql.selected.delete(table);
      }
      find('#sql-limits').textContent = `Up to ${fmt(result.rowLimit)} rows per table`;
      if (!editor.value && sql.tables.length && !sql.selected.size) {
        const table = sql.tables.includes('newsroom_jobs') ? 'newsroom_jobs' : sql.tables[0];
        select(table);
        setQuery(`SELECT *\nFROM ${table}\nLIMIT 25;`);
      }
      for(const table of sql.selected)loadSchema(table);
      drawTables();
      updateStatus();
      code.refresh();
    } catch (error) {
      tableContainer.innerHTML = `<div class="empty-state">${escapeHTML(error.message)}</div>`;
      find('#sql-limits').textContent = 'Table registry unavailable';
    } finally {
      refresh.disabled = false;
    }
  }

  function updateStatus() {
    const status = find('#sql-editor-status');
    status.textContent = sql.error || (sql.busy
      ? 'Fetching selected tables and running query…'
      : 'SQLite SELECT or WITH · samples are bounded and refreshed each run');
    status.classList.toggle('tool-error', Boolean(sql.error));
    status.hidden = !sql.error && !sql.busy;
    find('#run-query').disabled = sql.busy || !sql.selected.size;
    find('#clear-query').disabled = sql.busy || queries.length>=8;
    editor.readOnly = sql.busy;
  }
  function drawOutput() {
    for(const tab of root.querySelectorAll('[data-sql-tab]'))tab.setAttribute('aria-selected',String(tab.dataset.sqlTab===sql.tab));
    if(sql.tab==='plan'){
      const plan=sql.plan?.plan;
      output.innerHTML=Array.isArray(plan)&&plan.length?`<div class="result-toolbar"><strong>SQLite schema-only plan</strong><span>Preview of the local sampled query</span></div><div class="table-scroll"><table class="data-table"><thead><tr><th>Step</th><th>Parent</th><th>Operation</th></tr></thead><tbody>${plan.map(row=>`<tr><td>${fmt(row.step)}</td><td>${fmt(row.parent)}</td><td><code>${escapeHTML(row.operation)}</code></td></tr>`).join('')}</tbody></table></div>`:`<div class="empty-state">${escapeHTML(sql.plan?.message||'Type a valid query to preview its local plan.')}</div>`;
      return;
    }
    if(sql.tab==='history') {
      output.innerHTML=sql.history.length?`<div class="table-scroll"><table class="data-table"><thead><tr><th>Query</th><th>Status</th><th>Duration</th><th>Rows</th><th>Started</th></tr></thead><tbody>${sql.history.map((entry,i)=>`<tr><td><button class="query-history-button" data-history-index="${i}" title="Restore query">${escapeHTML(entry.query.replace(/\s+/g,' ').slice(0,120))}</button></td><td><span class="status-pill" data-tone="${entry.error?'bad':'good'}">${entry.error?'Failed':'Succeeded'}</span></td><td>${fmt(entry.seconds)}s</td><td>${entry.error?'—':fmt(entry.rows)}</td><td>${escapeHTML(entry.time)}</td></tr>`).join('')}</tbody></table></div>`:'<div class="empty-state">Run a query to see its execution history.</div>';
      return;
    }
    if(sql.busy){output.innerHTML='<div class="loading">Loading table samples from the SSH gateway</div>';return;}
    if(sql.error&&!sql.result){output.innerHTML=`<div class="empty-state">${escapeHTML(sql.error)}</div>`;return;}
    const result=sql.result;if(!result){output.innerHTML='<div class="empty-state">Run a query to view results here.</div>';return;}
    const sampled=Object.entries(result.source?.loaded||{}).map(([name,info])=>`${name}: ${fmt(info.rows)}${info.more?' sampled':''}`).join(' · ');
    output.innerHTML=`<div class="result-toolbar"><span><strong>${fmt(result.rows.length)} rows</strong>${sql.elapsed!=null?` · ${fmt(sql.elapsed)}s`:''}${result.truncated?' · result limited':''}</span><input id="result-filter" type="search" placeholder="Filter results" aria-label="Filter query results"><button class="button-secondary" id="download-results">${icon('download',14)} CSV</button></div><div class="table-scroll query-results"><table class="data-table"><thead><tr><th class="num row-number">#</th>${result.columns.map(column=>`<th>${escapeHTML(column)}</th>`).join('')}</tr></thead><tbody id="result-rows"></tbody></table></div><div class="panel-footer">${escapeHTML(sampled||'Sampled data')} · SQLite</div>`;
    const renderRows=()=>{const filter=(find('#result-filter').value||'').toLowerCase();find('#result-rows').innerHTML=result.rows.map((row,index)=>({row,index})).filter(({row})=>!filter||row.some(value=>stringify(value).toLowerCase().includes(filter))).map(({row,index})=>`<tr><td class="num row-number">${index+1}</td>${row.map(value=>`<td class="query-cell ${value==null?'null-cell':''}" title="${escapeHTML(stringify(value))}">${escapeHTML(stringify(value))}</td>`).join('')}</tr>`).join('');};
    find('#result-filter').oninput=renderRows;find('#download-results').onclick=()=>downloadCSV(result);renderRows();
  }
  async function run(selectedOnly=false) {
    const selection = editor.value.slice(editor.selectionStart,editor.selectionEnd);
    const query = selectedOnly && selection.trim() ? selection : editor.value;
    if (sql.busy || !sql.selected.size || !query.trim()) return;
    const tables = [...sql.selected];
    const started = Date.now();
    sql.busy = true;
    sql.error = '';
    sql.result = null;
    sql.elapsed = null;
    sql.tab = 'results';
    updateStatus();
    drawOutput();
    try {
      sql.result = await api('/api/sql', {query, tables});
    } catch (error) {
      sql.error = error.message;
    } finally {
      sql.busy = false;
      sql.elapsed = Math.round((Date.now()-started)/100)/10;
      sql.history.unshift({
        query, tables, seconds: sql.elapsed,
        rows: sql.result?.rows.length, error: sql.error, time: new Date(started).toLocaleTimeString(),
      });
      if (sql.history.length > 25) sql.history.pop();
      updateStatus();
      drawOutput();
    }
  }

  editor.onkeydown = event => {
    if ((event.metaKey || event.ctrlKey) && event.key === 'Enter') {
      event.preventDefault();
      run(event.shiftKey);
    } else if (event.key === 'Tab' && !sql.busy) {
      event.preventDefault();
      editor.setRangeText('  ', editor.selectionStart, editor.selectionEnd, 'end');
      code.refresh();
    } else if ((event.metaKey || event.ctrlKey) && event.shiftKey && event.key.toLowerCase()==='f') {
      event.preventDefault();code.format();
    }
  };
  search.oninput = drawTables;
  tableContainer.addEventListener('change', event => {
    const input = event.target.closest('[data-table-select]');
    if (!input) return;
    const table = input.dataset.tableSelect;
    if (input.checked) select(table);
    else {
      sql.selected.delete(table);
      sql.error = '';
    }
    drawTables();
    updateStatus();
    code.refresh();
  });
  tableContainer.addEventListener('click', event => {
    const column = event.target.closest('[data-column]');
    if(column&&!sql.busy){const value=column.dataset.column;const quoted=/^[A-Za-z_][A-Za-z0-9_]*$/.test(value)?value:'"'+value.replaceAll('"','""')+'"';editor.setRangeText(quoted,editor.selectionStart,editor.selectionEnd,'end');code.refresh();editor.focus();return;}
    const button = event.target.closest('[data-table-open]');
    if (button && !sql.busy) selectTable(button.dataset.tableOpen);
  });
  find('#tables-refresh').onclick = loadTables;
  find('#run-query').onclick = ()=>run();
  find('#copy-query').onclick = () => saveClipboard(editor.value);
  find('#format-query').onclick=()=>{if(!sql.busy)code.format();};
  find('#clear-query').onclick = () => {
    if(sql.busy||queries.length>=8)return;
    const id=nextTab++;
    queries.push({id,query:'',tables:[...sql.selected],result:null,error:'',elapsed:null,tab:'results'});
    openQuery(id);
  };
  find('#query-tab-list').onclick=event=>{
    if(sql.busy)return;
    const close=event.target.closest('[data-query-close]');
    if(close){
      const id=Number(close.dataset.queryClose);
      if(queries.length<=1)return;
      if(id===activeTab)openQuery(queries.find(item=>item.id!==id).id);
      queries.splice(queries.findIndex(item=>item.id===id),1);
      drawQueryTabs();return;
    }
    const tab=event.target.closest('[data-query-tab]');if(tab)openQuery(Number(tab.dataset.queryTab));
  };
  for (const tab of root.querySelectorAll('[data-sql-tab]')) {
    tab.onclick = () => {
      sql.tab = tab.dataset.sqlTab;
      drawOutput();
    };
  }
  output.addEventListener('click', event => {
    const button = event.target.closest('[data-history-index]');
    if (!button || sql.busy) return;
    const entry = sql.history[Number(button.dataset.historyIndex)];
    if (!entry) return;
    sql.selected = new Set(entry.tables);
    for(const table of sql.selected)loadSchema(table);
    setQuery(entry.query);
    sql.error = '';sql.result=null;sql.elapsed=null;
    drawTables();
    updateStatus();drawOutput();
    editor.focus();
  });
  drawQueryTabs();
  loadTables();
  updateStatus();
  drawOutput();
}

function terminalEntry(entry) {
  const result = entry.result || {};
  const status = entry.pending ? 'Running' : entry.error ? 'Failed' : result.exitCode === 0 ? 'Success' : `Exit ${result.exitCode ?? '—'}`;
  const tone = entry.pending ? 'running' : entry.error || result.exitCode !== 0 ? 'error' : 'success';
  const content = [result.stdout, result.stderr, entry.error].some(Boolean)
    ? `<pre>${escapeHTML(result.stdout || '')}${result.truncated ? '\n[Output truncated]' : ''}</pre>${result.stderr || entry.error ? `<pre class="stderr">${escapeHTML(result.stderr || entry.error)}</pre>` : ''}`
    : entry.pending ? '<div class="terminal-pending">Waiting for output…</div>' : '<div class="terminal-pending">Command completed.</div>';
  return `<div class="terminal-entry"><div class="terminal-entry-header"><span>${escapeHTML(entry.label)} <span class="terminal-prompt">$</span> ${escapeHTML(entry.command)}</span><small data-tone="${tone}">${status}</small></div>${content}</div>`;
}

function bindTerminal(root, workspace) {
  const find = selector => root.querySelector(selector);
  const output = find('#terminal-output'), input = find('#terminal-command'), target = find('#terminal-target');
  const history = [];
  let capabilities = workspace.terminal || {}, owner = capabilities.owner === true, jobId = null;
  const labels = {azure:'Local Azure', ssh:'VPS SSH', 'remote-azure':'VPS Azure'};
  const defaults = {azure:['az account show','az vm list','az group list','az resource list','az --version'],
    ssh:['uptime','hostname','df -h','free -h','docker ps','release status','backup status','watchdog status'],
    'remote-azure':['az --version','az account show','az group list']};
  function drawCommands() {
    let commands = target.value === 'ssh' ? capabilities.sshCommands || defaults.ssh : [...new Set(['az account show','az group list','az vm list','az --version',...(capabilities.azureCommands || defaults[target.value])])];
    if (owner && target.value !== 'ssh') commands = ['az login','az logout','az account set --subscription ', ...commands];
    const query = find('#terminal-search').value.toLowerCase();
    commands = commands.filter(command => command.toLowerCase().includes(query));
    find('#terminal-command-count').textContent = String(commands.length);
    find('#terminal-commands').innerHTML = commands.map(command => `<button class="terminal-command-option" data-command="${escapeHTML(command)}"><code>${escapeHTML(command)}</code>${icon('arrow',13)}</button>`).join('') || '<div class="empty-state">No matching commands.</div>';
    find('#terminal-login').hidden = !owner || target.value === 'ssh';
  }
  function drawAccess() {
    find('#terminal-mode').textContent = owner ? 'Owner · write enabled' : 'Read-only';
    find('#terminal-mode').dataset.owner = String(owner);
    find('#terminal-access-info').textContent = owner ? '' : 'Launch red-letter-pager web --write for owner administration.';
    find('#terminal-access-info').hidden=owner;
    find('#terminal-help').textContent = owner ? 'Azure sign-in opens your local browser or streams a device code for the VPS. For prompts requiring stdin, use the native SSH shell.' : 'Use the available read-only commands. Owner mode is enabled at launch.';
    drawCommands();
  }
  function drawOutput() {
    const busy = history.at(-1)?.pending === true;
    const nearEnd = output.scrollHeight-output.scrollTop-output.clientHeight < 60;
    output.innerHTML = history.length ? history.map(terminalEntry).join('') : '<div class="terminal-empty"><strong>Ready for a command</strong><p>Choose a target, select a command from the reference, or enter a command below.</p></div>';
    if (nearEnd || !history.length) output.scrollTop = output.scrollHeight;
    find('#terminal-run').disabled = target.disabled = busy;
    find('#terminal-login').disabled = busy;
    find('#terminal-clear').disabled = busy;
    find('#terminal-cancel').hidden = !busy || !jobId;
    find('#terminal-status').textContent = busy ? 'Command running · waiting for output' : `${labels[target.value]} · ${owner ? 'Owner access' : 'Read-only'} · bounded output`;
  }
  async function execute(command) {
    if (history.at(-1)?.pending || !command) return;
    if (owner && !window.confirm(`Execute on ${labels[target.value]}?\n\n${command}`)) return;
    const entry = {target:target.value,label:labels[target.value],command,pending:true};
    history.push(entry);
    if(history.length>25) history.shift();
    input.value = '';
    drawOutput();
    output.scrollTop = output.scrollHeight;
    try {
      if(owner) {
        const job = await api('/api/terminal/start',{target:entry.target,command,confirmed:true});
        jobId = job.id; drawOutput();
        for (;;) {
          entry.result = await api('/api/terminal/'+jobId);
          entry.pending = entry.result.status === 'running';
          drawOutput();
          if(!entry.pending) break;
          await new Promise(resolve=>setTimeout(resolve,800));
        }
      } else entry.result = await api('/api/terminal',{target:entry.target,command});
    } catch(error) { entry.error = error.message; }
    finally { jobId=null; entry.pending=false; drawOutput(); if(root.isConnected) input.focus(); }
  }
  find('#terminal-form').onsubmit=event=>{event.preventDefault();execute(input.value.trim());};
  find('#terminal-login').onclick=()=>execute('az login');
  find('#terminal-cancel').onclick=async()=>{if(jobId){try{await api('/api/terminal/cancel',{id:jobId});}catch(error){find('#terminal-status').textContent=error.message;}}};
  target.onchange=()=>{input.value='';input.placeholder=defaults[target.value][0];drawCommands();drawOutput();};
  input.onkeydown=event=>{if(event.key==='ArrowUp'&&!history.at(-1)?.pending){const previous=history.findLast(entry=>entry.target===target.value);if(previous){event.preventDefault();input.value=previous.command;}}};
  find('#terminal-clear').onclick=()=>{if(!history.at(-1)?.pending){history.length=0;drawOutput();}};
  find('#terminal-search').oninput=drawCommands;
  find('#terminal-reference').onclick=()=>{const guide=find('#terminal-guide');guide.hidden=!guide.hidden;find('.terminal-grid').classList.toggle('reference-open',!guide.hidden);find('#terminal-reference').setAttribute('aria-expanded',String(!guide.hidden));if(!guide.hidden)find('#terminal-search').focus();};
  find('#terminal-commands').onclick=event=>{const button=event.target.closest('[data-command]');if(button){input.value=button.dataset.command;input.focus();}};
  drawAccess();drawOutput();
  api('/api/workspace').then(value=>{capabilities=value.terminal||{};owner=capabilities.owner===true;drawAccess();drawOutput();api('/api/views/overview').then(connected).catch(()=>{});}).catch(error=>{find('#terminal-status').textContent=error.message;});
}

function bindAdministration(root, workspace) {
  const find = selector => root.querySelector(selector);
  let owner = workspace.owner === true, tab=root.dataset.adminTab||'settings', settings=[], feeds=[], busy=false;
  const settingDrafts=new Map();
  let originalFeed='';
  const status = (message,error=false)=>{const el=find('#admin-result');el.textContent=message;el.hidden=!message;el.classList.toggle('tool-error',error);};
  function access() {
    find('#admin-mode').textContent=owner?'Owner · write enabled':'Read-only';
    find('#admin-mode').dataset.owner=String(owner);
    find('#admin-mode-info').textContent=owner?'Changes are recorded in the administration audit log.':'Launch red-letter-pager web --write to save changes.';
  }
  async function action(name, params, description) {
    if(!owner||busy||!window.confirm(description)) return false;
    busy=true;status('Applying change…');
    try {
      const result=await api('/api/admin',{action:name,params,confirmed:true});
      status(name==='feed_test'&&result.count!=null?`Feed test returned ${result.count} reports.`:'Action completed successfully.');
      return true;
    } catch(error){status(error.message,true);return false;}
    finally{busy=false;}
  }
  function drawSettings() {
    const query=(find('#admin-search')?.value||'').toLowerCase();
    const group=find('#admin-group')?.value||'';
    const rows=settings.filter(row=>(!group||row.group===group)&&[row.key,row.group,row.description].some(value=>String(value||'').toLowerCase().includes(query)));
    find('#admin-settings-list').innerHTML=rows.map(row=>{
      const original=row.value==null?'':String(row.value);
      const value=settingDrafts.get(row.key)??original;
      const inputLabel=`aria-label="${escapeHTML(row.description||row.key)}"`;
      const selectAccess=owner?'':'disabled';
      const textAccess=owner?'':'readonly';
      const control=row.type==='boolean'?`<select data-setting-input="${escapeHTML(row.key)}" ${inputLabel} ${selectAccess}><option value="true" ${value==='true'?'selected':''}>Enabled</option><option value="false" ${value==='false'?'selected':''}>Disabled</option></select>`:row.type==='choice'?`<select data-setting-input="${escapeHTML(row.key)}" ${inputLabel} ${selectAccess}>${(row.options||[]).map(option=>`<option value="${escapeHTML(option)}" ${String(option)===value?'selected':''}>${escapeHTML(option)}</option>`).join('')}</select>`:row.group==='Prompts'?`<textarea data-setting-input="${escapeHTML(row.key)}" ${inputLabel} ${textAccess} rows="3">${escapeHTML(value)}</textarea>`:`<input data-setting-input="${escapeHTML(row.key)}" ${inputLabel} ${textAccess} type="${['integer','number'].includes(row.type)?'number':'text'}" ${row.type==='number'?'step="any"':''} value="${escapeHTML(value)}" ${row.min!=null?`min="${escapeHTML(row.min)}"`:''} ${row.max!=null?`max="${escapeHTML(row.max)}"`:''}>`;
      return `<div class="setting-row" data-setting="${escapeHTML(row.key)}"><div class="setting-info"><strong title="${escapeHTML(row.key)}">${escapeHTML(row.description||row.key)}</strong><span class="setting-group">${escapeHTML(row.group||'General')}${row.origin?` · ${escapeHTML(row.origin)}`:''}</span>${row.systemPrompt?`<details class="setting-prompt"><summary>Built-in prompt</summary><pre>${escapeHTML(row.systemPrompt)}</pre></details>`:''}</div><div class="setting-control">${control}<button class="button-secondary" data-setting-save ${owner&&value!==original?'':'disabled'}>Save</button>${row.origin==='database'?`<button class="button-quiet" data-setting-reset ${owner?'':'disabled'} title="Reset setting override">Reset</button>`:'<span></span>'}</div></div>`;
    }).join('')||'<div class="empty-state">No matching settings.</div>';
  }
  root.addEventListener('input',event=>{
    const input=event.target.closest('[data-setting-input]');
    if(!input)return;
    const config=settings.find(row=>row.key===input.dataset.settingInput);
    if(!config)return;
    const original=config.value==null?'':String(config.value);
    if(input.value===original)settingDrafts.delete(config.key);
    else settingDrafts.set(config.key,input.value);
    input.closest('.setting-row').querySelector('[data-setting-save]').disabled=!owner||input.value===original;
  });
  function sourceList() {
    const input=find('#admin-source-search'), select=find('#admin-source');
    const previous=select.value, query=input.value.toLowerCase();
    select.innerHTML='<option value="">Choose a feed</option>'+feeds.filter(row=>[row.id,row.publisher].some(value=>String(value||'').toLowerCase().includes(query))).map(row=>`<option value="${escapeHTML(row.id)}">${escapeHTML(row.publisher||row.id)} · ${escapeHTML(row.id)}</option>`).join('');
    if([...select.options].some(option=>option.value===previous))select.value=previous;
  }
  const feedFields=[
    ['id','Source ID','text'],['publisher','Publisher','text'],['url','RSS URL','url'],['section','Desk','select'],
    ['source_page','Source page','url'],['terms_url','Terms URL','url'],
    ['poll_minutes','Poll interval (minutes)','number'],['min_poll_minutes','Minimum interval (minutes)','number'],
    ['independence_group','Independence group','text'],['article_hosts','Allowed article hosts','list'],
    ['image_hosts','Allowed image hosts','list'],['permission_basis','Permission basis','text']
  ];
  const permissions=[['embedding_allowed','Discovery / embeddings'],['public_reuse','Public reuse'],['synthesis_allowed','Editorial synthesis'],
    ['body_retrieval_allowed','Article retrieval'],['body_model_allowed','Model use'],['article_evidence_allowed','Article evidence'],
    ['feed_brief_allowed','Feed briefs'],['feed_brief_fallback_allowed','Feed brief fallback'],
    ['image_storage_allowed','Image storage'],['image_publication_allowed','Image publication'],['primary_source','Primary source']];
  function fieldMarkup(entry,existing){
    return feedFields.map(([key,label,type])=>{
      const value=entry[key]??'';
      const attr=`data-feed-field="${key}" data-field-type="${type}" ${!owner||(key==='id'&&existing)?'disabled':''}`;
      const control=type==='select'?`<select ${attr}>${['world','india','politics','business','tech','sports','culture'].map(desk=>`<option value="${desk}" ${value===desk?'selected':''}>${desk}</option>`).join('')}</select>`:
      `<input ${attr} type="${type==='list'?'text':type}" value="${escapeHTML(Array.isArray(value)?value.join(', '):value)}" ${type==='number'?'min="1"':''}>`;
      return `<label>${label}${control}</label>`;
    }).join('');
  }
  function drawFeedFields(entry,existing) {
    find('#feed-fields').innerHTML=fieldMarkup(entry,existing);
    find('#feed-permissions').innerHTML=permissions.map(([key,label])=>`<label class="permission-option"><input type="checkbox" data-feed-field="${key}" data-field-type="boolean" ${entry[key]===true?'checked':''} ${owner?'':'disabled'}><span>${label}</span></label>`).join('');
  }
  function updateFeedSave() {
    const button=find('[data-feed-action="feed_save"]');
    if(!button)return;
    try{
      button.disabled=!owner||JSON.stringify(JSON.parse(find('#admin-feed-editor').value))===originalFeed;
    }catch{button.disabled=true;}
  }
  function drawSource(newFeed=false) {
    const row=feeds.find(feed=>feed.id===find('#admin-source').value);
    const entry=row?Object.fromEntries(Object.entries(row).filter(([key])=>!['health','enabled','override'].includes(key))):newFeed?{id:'',publisher:'',section:'world',url:'https://',poll_minutes:15,min_poll_minutes:15,embedding_allowed:false}:null;
    find('#admin-feed-state').textContent=row?`${row.publisher||row.id} · ${row.enabled===false?'Disabled':'Enabled'} · ${row.health?.state||'unpolled'}`:newFeed?'New feed':'Select a feed';
    find('#feed-empty').hidden=Boolean(entry);
    find('#feed-form').hidden=!entry;
    if(entry){
      find('#admin-feed-editor').value=JSON.stringify(entry,null,2);
      originalFeed=JSON.stringify(entry);
      find('#admin-feed-editor').oninput=updateFeedSave;
      drawFeedFields(entry,Boolean(row));
      find('#admin-feed-editor').onchange=()=>{
        try{const value=JSON.parse(find('#admin-feed-editor').value);if(!value||typeof value!=='object'||Array.isArray(value))throw Error();drawFeedFields(value,Boolean(row));status('');}
        catch{status('Enter valid JSON before editing structured fields.',true);}
      };
    }
    for(const button of root.querySelectorAll('[data-feed-action]')){
      const action=button.dataset.feedAction;
      button.hidden=(newFeed&&action!=='feed_create')||(!newFeed&&action==='feed_create')||(row&&action==='feed_enable'&&row.enabled!==false)||(row&&action==='feed_disable'&&row.enabled===false)||(action==='feed_reset'&&!row?.override);
      button.disabled=!owner||(!row&&action!=='feed_create')||(action==='feed_reset'&&!row?.override)||action==='feed_save';
    }
  }
  function changeFeedField(input) {
    const editor=find('#admin-feed-editor');
    try{
      const value=JSON.parse(editor.value),key=input.dataset.feedField,type=input.dataset.fieldType;
      if(type==='number'&&(!input.value.trim()||!input.checkValidity())){status('Enter a valid polling interval.',true);return;}
      value[key]=type==='boolean'?input.checked:type==='number'?Number(input.value):type==='list'?input.value.split(',').map(host=>host.trim()).filter(Boolean):input.value;
      editor.value=JSON.stringify(value,null,2);updateFeedSave();status('');
    }catch{status('Correct the advanced JSON before editing fields.',true);}
  }
  async function load() {
    access();
    const content=find('#admin-content');
    if(tab==='settings'){
      content.innerHTML='<div class="admin-toolbar"><input type="search" id="admin-search" placeholder="Search settings" aria-label="Search settings"><select id="admin-group" aria-label="Filter settings group"><option value="">All groups</option></select><button class="button-quiet" id="admin-refresh">Refresh</button></div><div id="admin-settings-list" class="settings-list"></div>';
      try{settings=await api('/api/admin/settings');connected();if(tab!=='settings')return;find('#admin-group').innerHTML='<option value="">All groups</option>'+[...new Set(settings.map(row=>row.group).filter(Boolean))].map(group=>`<option value="${escapeHTML(group)}">${escapeHTML(group)}</option>`).join('');if(root.dataset.group){const group=[...find('#admin-group').options].find(o=>o.value.toLowerCase()===root.dataset.group.toLowerCase());if(group)find('#admin-group').value=group.value;root.dataset.group='';}drawSettings();find('#admin-search').oninput=drawSettings;find('#admin-group').onchange=drawSettings;find('#admin-refresh').onclick=load;}
      catch(error){status(error.message,true);}
    }else if(tab==='sources'){
      content.innerHTML=`<div class="admin-toolbar"><input id="admin-source-search" type="search" placeholder="Find a publisher" aria-label="Find a publisher"><select id="admin-source" aria-label="Select source" disabled><option>Loading feeds…</option></select><button class="button-secondary" id="admin-new-source" disabled>New feed</button></div>
        <div id="feed-empty" class="empty-state">Select a feed to inspect or edit its configuration.</div>
        <div class="admin-source-details" id="feed-form" hidden><div class="feed-heading"><strong id="admin-feed-state"></strong><div class="admin-source-actions">${[['feed_save','Save changes'],['feed_create','Create feed'],['feed_test','Test'],['feed_due','Poll now'],['feed_enable','Enable'],['feed_disable','Disable'],['feed_reset','Reset override']].map(([key,label])=>`<button class="${['feed_save','feed_create'].includes(key)?'button-primary':'button-secondary'}" data-feed-action="${key}" disabled>${label}</button>`).join('')}</div></div>
          <div class="feed-form-columns"><section><h3>Source configuration</h3><div id="feed-fields" class="feed-fields"></div></section><section><h3>Evidence and permissions</h3><div id="feed-permissions" class="feed-permissions"></div></section></div>
          <details class="feed-advanced"><summary>Advanced configuration (JSON)</summary><textarea id="admin-feed-editor" aria-label="Feed configuration JSON" spellcheck="false" ${owner?'':'readonly'}></textarea></details>
        </div>`;
      try{feeds=await api('/api/views/sources');connected();if(tab!=='sources')return;sourceList();find('#admin-source').disabled=false;find('#admin-new-source').disabled=!owner;if(root.dataset.source){find('#admin-source').value=root.dataset.source;root.dataset.source='';}drawSource();find('#admin-source-search').oninput=()=>{sourceList();drawSource();};find('#admin-source').onchange=()=>drawSource();find('#admin-new-source').onclick=()=>{find('#admin-source').value='';drawSource(true);};find('#feed-form').onchange=event=>{if(event.target.matches('[data-feed-field]'))changeFeedField(event.target);};}
      catch(error){status(error.message,true);}
    }else{
      content.innerHTML='<div class="admin-job"><h2>Retry a held assignment</h2><p>Use the job ID from the Pipeline or SQL Editor. The backend applies its existing eligibility and retry checks.</p><label for="admin-job-id">Job ID</label><input id="admin-job-id" placeholder="writer:assign_…:1"><button class="button-primary" id="admin-job-retry" '+(owner?'':'disabled')+'>Queue retry</button></div>';
      find('#admin-job-retry').onclick=()=>{const id=find('#admin-job-id').value.trim();if(id)action('retry_job',{id},'Retry this held job?');};
    }
  }
  root.onclick=async event=>{
    const setting=event.target.closest('[data-setting-save],[data-setting-reset]');
    if(setting){
      const row=setting.closest('[data-setting]'), key=row.dataset.setting, config=settings.find(r=>r.key===key);
      const reset=setting.hasAttribute('data-setting-reset');
      let value=row.querySelector('[data-setting-input]').value;
      if(!reset&&['integer','number'].includes(config.type)){if(!value.trim()||!row.querySelector('[data-setting-input]').checkValidity()){status('Enter a valid number within the allowed range.',true);return;}value=Number(value);}
      if(config.type==='boolean') value=value==='true';
      if(await action(reset?'setting_reset':'setting_set',reset?{key}:{key,value},`${reset?'Reset':'Save'} ${key}?`)){settingDrafts.delete(key);settings=await api('/api/admin/settings');if(tab==='settings')drawSettings();}
      return;
    }
    const button=event.target.closest('[data-feed-action]');
    if(button){
      const operation=button.dataset.feedAction, selected=find('#admin-source').value;
      let params={id:selected};
      if(['feed_save','feed_create'].includes(operation)){
        let entry;try{entry=JSON.parse(find('#admin-feed-editor').value);}catch{status('Enter a valid JSON feed configuration.',true);return;}
        if(!entry||typeof entry!=='object'||Array.isArray(entry)||!entry.id){status('A feed ID is required.',true);return;}
        const existing=feeds.find(row=>row.id===selected);
        params={id:operation==='feed_create'?entry.id:selected,entry,enabled:existing?.enabled!==false};
      }
      if(!params.id){status('Select a feed or enter a new feed ID.',true);return;}
      if(await action(operation,params,`${button.textContent} ${params.id}?`)){
        feeds=await api('/api/views/sources');if(tab==='sources'){sourceList();find('#admin-source').value=params.id;drawSource();}
      }
    }
  };
  root.addEventListener('pager-admin-tab',()=>{tab=root.dataset.adminTab||'settings';status('');load();});
  api('/api/workspace').then(value=>{owner=value.owner===true;load();}).catch(error=>{status(error.message,true);load();});
}

export function bindTools(root,page,workspace){
  if(page==='SQL Editor')bindSQL(root);
  else if(page==='Administration')bindAdministration(root,workspace);
  else bindTerminal(root,workspace);
}
