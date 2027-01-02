import { icon, escapeHTML } from './icons.js';

const stringify = value => value == null ? 'NULL' : typeof value === 'object' ? JSON.stringify(value) : String(value);
const fmt = value => typeof value === 'number' ? value.toLocaleString() : '—';
const api = window.pagerJSON;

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
  const sql = {tables: [], selected: new Set(), result: null, history: [], busy: false, error: '', tab: 'results'};
  const search = find('#table-search');
  const updateNumbers=lineNumbers(editor,find('#sql-line-numbers'));
  function setQuery(value) {
    editor.value = value;
    updateNumbers();
  }

  function select(table) {
    if (!sql.selected.has(table) && sql.selected.size >= 6) {
      sql.error = 'Select up to six tables for each query.';
      updateStatus();
      return false;
    }
    sql.selected.add(table);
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
    tableContainer.innerHTML=filtered.length?filtered.map(table=>`<div class="catalog-row"><label title="Include ${escapeHTML(table)}"><input type="checkbox" data-table-select="${escapeHTML(table)}" ${sql.selected.has(table)?'checked':''}></label><button data-table-open="${escapeHTML(table)}" title="Create SELECT query for ${escapeHTML(table)}">${icon('SQL Editor',13)}<span>${escapeHTML(table)}</span></button></div>`).join(''):'<div class="empty-state">No matching tables.</div>';
    find('#selected-tables').textContent=`${sql.selected.size} of 6 tables selected`;
  }
  async function loadTables() {
    const refresh = find('#tables-refresh');
    refresh.disabled = true;
    try {
      const result = await api('/api/sql/tables');
      sql.tables = result.tables || [];
      for (const table of sql.selected) {
        if (!sql.tables.includes(table)) sql.selected.delete(table);
      }
      find('#sql-limits').textContent = `Up to ${fmt(result.rowLimit)} rows per table`;
      if (!editor.value && sql.tables.length && !sql.selected.size) {
        const table = sql.tables.includes('newsroom_jobs') ? 'newsroom_jobs' : sql.tables[0];
        select(table);
        setQuery(`SELECT *\nFROM ${table}\nLIMIT 25;`);
      }
      drawTables();
      updateStatus();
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
    find('#run-query').disabled = sql.busy || !sql.selected.size;
    editor.readOnly = sql.busy;
  }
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
    const query = editor.value;
    if (sql.busy || !sql.selected.size || !query.trim()) return;
    const tables = [...sql.selected];
    const started = Date.now();
    sql.busy = true;
    sql.error = '';
    sql.result = null;
    sql.tab = 'results';
    updateStatus();
    drawOutput();
    try {
      sql.result = await api('/api/sql', {query, tables});
    } catch (error) {
      sql.error = error.message;
    } finally {
      sql.busy = false;
      sql.history.unshift({
        query, tables, seconds: Math.round((Date.now() - started) / 100) / 10,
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
      run();
    } else if (event.key === 'Tab' && !sql.busy) {
      event.preventDefault();
      editor.setRangeText('  ', editor.selectionStart, editor.selectionEnd, 'end');
      updateNumbers();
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
  });
  tableContainer.addEventListener('click', event => {
    const button = event.target.closest('[data-table-open]');
    if (button && !sql.busy) selectTable(button.dataset.tableOpen);
  });
  find('#tables-refresh').onclick = loadTables;
  find('#run-query').onclick = run;
  find('#copy-query').onclick = () => saveClipboard(editor.value);
  find('#clear-query').onclick = () => {
    if (sql.busy) return;
    setQuery('');
    sql.result = null;
    sql.error = '';
    sql.tab = 'results';
    updateStatus();
    drawOutput();
    editor.focus();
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
    setQuery(entry.query);
    sql.error = '';
    drawTables();
    updateStatus();
    editor.focus();
  });
  loadTables();
  updateStatus();
  drawOutput();
}

function terminalEntry(entry) {
  let status, content;
  if (entry.pending) {
    status = 'Running';
    content = '<div class="terminal-pending">Executing command…</div>';
  } else if (entry.error) {
    status = 'Failed';
    content = `<pre class="stderr">${escapeHTML(entry.error)}</pre>`;
  } else {
    const {exitCode, stdout, stderr, truncated} = entry.result;
    status = `Exit ${exitCode ?? '—'}`;
    content = `<pre>${escapeHTML(stdout || '')}${truncated ? '\n[Output truncated]' : ''}</pre>`;
    if (stderr) content += `<pre class="stderr">${escapeHTML(stderr)}</pre>`;
  }
  return `<div class="terminal-entry">
    <div class="terminal-entry-header">
      <span>${escapeHTML(entry.target)} <span class="terminal-prompt">$</span> ${escapeHTML(entry.command)}</span>
      <small>${status}</small>
    </div>${content}</div>`;
}

function bindTerminal(root, workspace) {
  const find = selector => root.querySelector(selector);
  const output = find('#terminal-output');
  const input = find('#terminal-command');
  const target = find('#terminal-target');
  const history = [];
  let capabilities = workspace.terminal || {};
  const defaults = {
    azure: ['az account show', 'az vm list', 'az group list', 'az resource list', 'az --version'],
    ssh: ['uptime', 'hostname', 'df -h', 'free -h', 'docker ps', 'release status', 'backup status', 'watchdog status'],
    'remote-azure': ['az --version', 'az account show', 'az group list'],
  };

  function drawCommands() {
    const commands = target.value === 'ssh'
      ? capabilities.sshCommands || defaults.ssh
      : [...new Set(['az --version', ...(capabilities.azureCommands || defaults[target.value])])];
    find('#terminal-commands').innerHTML = commands.map(command =>
      `<button class="terminal-command-option" data-command="${escapeHTML(command)}">
        <code>${escapeHTML(command)}</code>${icon('arrow', 13)}</button>`
    ).join('');
  }

  function drawOutput() {
    const busy = history.at(-1)?.pending === true;
    output.innerHTML = history.length
      ? history.map(terminalEntry).join('')
      : '<div class="terminal-empty">Select a target and run an available command.</div>';
    output.scrollTop = output.scrollHeight;
    find('#terminal-run').disabled = target.disabled = busy;
    find('#terminal-status').textContent = busy
      ? 'Executing read-only command…'
      : 'Read-only commands · output limited';
  }

  find('#terminal-form').onsubmit = async event => {
    event.preventDefault();
    const command = input.value.trim();
    if (history.at(-1)?.pending || !command) return;
    const entry = {target: target.value, command, pending: true};
    history.push(entry);
    if (history.length > 25) history.shift();
    drawOutput();
    try {
      entry.result = await api('/api/terminal', {target: entry.target, command});
    } catch (error) {
      entry.error = error.message;
    } finally {
      entry.pending = false;
      drawOutput();
      if (root.isConnected) input.focus();
    }
  };
  target.onchange = () => {
    input.value = '';
    input.placeholder = defaults[target.value][0];
    drawCommands();
  };
  input.onkeydown = event => {
    if (event.key !== 'ArrowUp' || history.at(-1)?.pending) return;
    const previous = history.findLast(entry => entry.target === target.value);
    if (previous) {
      event.preventDefault();
      input.value = previous.command;
    }
  };
  find('#terminal-clear').onclick = () => {
    if (!history.at(-1)?.pending) {
      history.length = 0;
      drawOutput();
    }
  };
  find('#terminal-commands').onclick = event => {
    const button = event.target.closest('[data-command]');
    if (button) {
      input.value = button.dataset.command;
      input.focus();
    }
  };
  drawCommands();
  drawOutput();
  if (!workspace.terminal) {
    api('/api/workspace').then(value => {
      capabilities = value.terminal || {};
      drawCommands();
    }).catch(() => {});
  }
}

export function bindTools(root,page,workspace){if(page==='SQL Editor')bindSQL(root);else bindTerminal(root,workspace);}
