import { icon, escapeHTML as esc } from './icons.js';
import { renderOverview, bindOverview } from './overview.js';
import { renderView, bindViews, mountViewComponents, captureViewControls } from './views.js';
import { renderDiagnostics, bindDiagnostics, loadDiagnostics, renderAssistant, bindAssistant, loadAssistant, setAssistantPage, setAssistantMode } from './diagnostics.js';
import { renderTools, bindTools } from './tools.js';
import { installPrimitives, mountWorkspaceTabs, pruneComponents } from './ui.js';

const $ = selector => document.querySelector(selector);
const root = $('#content');
const sections = [
  {name: 'Newsroom', pages: ['Overview','Editions','Diagnostics','Pipeline','Models','Sources']},
  {name: 'Workspace', pages: ['SQL Editor','Administration','Feed management','Job recovery','Terminal','Operations','Assistant']}
];
const navigation = [
  {name:'Newsroom', pages:['Overview','Editions','Pipeline','Sources']},
  {name:'Workspace', pages:['SQL Editor','Administration']}
];
const workspaceGroups = [
  {parent:'Editions', items:[{value:'Editions',label:'Inventory'},{value:'Diagnostics',label:'Diagnostics'}]},
  {parent:'Pipeline', items:[{value:'Pipeline',label:'Activity'},{value:'Models',label:'Models & quotas'}]},
  {parent:'Administration', items:[{value:'Administration',label:'Settings'},{value:'Feed management',label:'Feeds'},{value:'Job recovery',label:'Recovery'},{value:'Terminal',label:'Terminal'},{value:'Operations',label:'Infrastructure'}]}
];
const pages = sections.flatMap(section => section.pages);
const groupFor = name => workspaceGroups.find(group=>group.items.some(item=>item.value===name));
const viewRoutes = {Overview:'overview', Pipeline:'pipeline', Sources:'sources', Editions:'editions', Models:'models', Operations:'operations'};
const cache = new Map(), specialPages = new Map(), scrollPositions = new Map();
const sourceFor = name => ['Pipeline', 'Models'].includes(name) ? 'pipeline' : viewRoutes[name];
const needsAnalytics = name => ['Overview','Pipeline','Models','Operations','Editions'].includes(name);
const fresh = record => record && Date.now() - record.updated < 90000;
let routeOptions = {};
let workspace = {}, page, generation = 0, analyticsRequest = null, analyticsCheckedAt = 0, pendingDraw = false;
const palette = $('#dialog');
const href = name => '#' + encodeURIComponent(name);
const time = value => new Date(value).toLocaleTimeString([], {hour:'2-digit', minute:'2-digit'});
const getPage = () => { try { return pages.find(name => name === decodeURIComponent(location.hash.slice(1).split('?')[0])) || 'Overview'; } catch { return 'Overview'; } };

$('nav').innerHTML = navigation.map(section => `<div class="nav-section">${section.name}</div>${section.pages.map(name => `<a href="${href(name)}" data-page="${name}">${icon(name)}<span>${name}</span></a>`).join('')}`).join('');
for (const id of ['menu','search','help','refresh']) $('#' + id).insertAdjacentHTML('afterbegin', icon(id));
$('#resource').insertAdjacentHTML('beforeend', icon('chevron', 13));
$('#menu').onclick = () => document.body.classList.toggle('fold');

const systemTheme = matchMedia('(prefers-color-scheme: dark)');
let preference = 'system';
try { preference = localStorage.getItem('pager-theme') || 'system'; } catch {}
if (!['light','dark','system'].includes(preference)) preference = 'system';
function applyTheme(value, persist = true) {
  preference = value;
  const dark = value === 'dark' || (value === 'system' && systemTheme.matches);
  document.documentElement.dataset.theme = dark ? 'dark' : 'light';
  const logo = dark ? '/pager-logo-dark.svg' : '/pager-logo.svg';
  $('#brand-logo').src = logo;
  $('#assistant-logo').src = logo;
  $('link[rel="icon"]').href = logo;
  $('#appearance').innerHTML = icon(value === 'system' ? 'system' : dark ? 'moon' : 'sun', 17);
  $('#appearance-menu').innerHTML = `<div class="menu-label">Appearance</div>${[['light','Light','sun'],['dark','Dark','moon'],['system','System','system']].map(([key,label,symbol]) => `<button class="menu-option" data-theme-option="${key}" aria-pressed="${key === preference}">${icon(symbol)}<span class="option-text">${label}</span>${key===preference?icon('check',14):''}</button>`).join('')}`;
  if (persist) try { localStorage.setItem('pager-theme', value); } catch {}
}
applyTheme(preference, false);
systemTheme.addEventListener('change', () => { if (preference === 'system') applyTheme(preference, false); });
$('#appearance-menu').onclick = event => { const option = event.target.closest('[data-theme-option]'); if (option) { applyTheme(option.dataset.themeOption); closeMenus(); $('#appearance').focus(); } };

function closeMenus(except = null) {
  for (const id of ['resource','appearance']) if (id !== except) { $(`#${id}-menu`).hidden = true; $(`#${id}`).setAttribute('aria-expanded','false'); }
}
function setupMenu(id) {
  const button = $('#' + id), panel = $(`#${id}-menu`);
  button.onclick = () => { const opening = panel.hidden; closeMenus(); panel.hidden = !opening; button.setAttribute('aria-expanded', String(opening)); if (opening) panel.querySelector('button,a')?.focus(); };
  panel.onkeydown = event => {
    const options = [...panel.querySelectorAll('button,a')];
    if (event.key === 'Escape') { closeMenus(); button.focus(); }
    else if (['ArrowDown','ArrowUp'].includes(event.key)) { event.preventDefault(); const direction = event.key==='ArrowDown'?1:-1; const next = (options.indexOf(document.activeElement)+direction+options.length)%options.length; options[next]?.focus(); }
  };
}
setupMenu('resource'); setupMenu('appearance');
document.addEventListener('click', event => { if (!event.target.closest('.menu-anchor')) closeMenus(); });
$('#resource-menu').addEventListener('click', event => { if (event.target.closest('a')) closeMenus(); if(event.target.closest('[data-open-assistant]')){closeMenus(); openAssistant();} });

function renderResource() {
  const environment = workspace.environment || 'SSH';
  const host = workspace.host || 'Configured SSH host';
  $('#environment').textContent = environment;
  $('#resource-name').textContent = environment === 'SSH' ? 'Newsroom' : `${environment === 'prod' ? 'Production' : environment === 'staging' ? 'Staging' : environment} newsroom`;
  $('#resource-menu').innerHTML = `<div class="menu-label">${workspace.owner ? "Owner session" : "Read-only session"}</div><div class="workspace-info"><strong>${esc(environment==='prod'?'Production':environment==='staging'?'Staging':environment)}</strong><small>${esc(host)}</small></div><div class="menu-rule"></div><a class="menu-option" href="#Terminal">${icon('Terminal',18)}<span class="option-text">Terminal</span>${icon('arrow',13)}</a><a class="menu-option" href="#Operations">${icon('server',18)}<span class="option-text">Infrastructure</span>${icon('arrow',13)}</a><a class="menu-option" href="#Administration">${icon('Administration',18)}<span class="option-text">Settings</span>${icon('arrow',13)}</a>`;

}
renderResource();
const getJSON = path => window.pagerJSON(path, undefined, 'Unable to load data from Pager.');
getJSON('/api/workspace').then(value => { workspace = value || {}; renderResource(); }).catch(() => {});

let assistantNode, dockWanted=false, previousWorkspace='Overview';
const assistantDock=$('#assistant-dock'), assistantContent=$('#assistant-content'), assistantToggle=$('#assistant-toggle');
assistantToggle.insertAdjacentHTML('afterbegin',icon('Chat',17));
$('#assistant-expand').innerHTML=icon('external',16);
$('#assistant-close').innerHTML=icon('close',18);
function mountAssistant(container, mode) {
  if(!assistantNode){container.innerHTML=renderAssistant();assistantNode=container.querySelector('[data-pager-assistant]');bindAssistant(assistantNode);}
  else if(assistantNode.parentElement!==container)container.append(assistantNode);
  setAssistantPage(page==='Assistant'?previousWorkspace:page||'Overview');setAssistantMode(mode);loadAssistant(assistantNode);
}
function showDock() {
  if(page==='Assistant')return;
  assistantDock.hidden=false;mountAssistant(assistantContent,'dock');document.body.classList.add('assistant-open');assistantToggle.setAttribute('aria-expanded','true');assistantToggle.setAttribute('aria-label','Close assistant');assistantToggle.title='Close assistant';
}
function openAssistant(){dockWanted=true;if(page==='Assistant'){location.hash='#'+encodeURIComponent(previousWorkspace);return;}showDock();}
function hideDock(){assistantDock.hidden=true;document.body.classList.remove('assistant-open');assistantToggle.setAttribute('aria-expanded','false');assistantToggle.setAttribute('aria-label','Open assistant');assistantToggle.title='Open assistant';}
function closeAssistant(){dockWanted=false;hideDock();assistantToggle.focus();}
assistantToggle.onclick=()=>page==='Assistant'?openAssistant():assistantDock.hidden?openAssistant():closeAssistant();
$('#assistant-close').onclick=closeAssistant;
$('#assistant-expand').onclick=()=>{location.hash='#Assistant';};

function openModal(markup) {
  closeMenus();
  $('#modal').innerHTML = markup;
  if (!palette.open) palette.showModal();
}
function openSearch() {
  openModal(`<div class="palette-input">${icon('search',17)}<input id="query" aria-label="Find a workspace page" placeholder="Search pages…" autocomplete="off"></div><div id="results" role="listbox" aria-label="Workspace pages"></div><div class="palette-footer"><span><kbd>↑</kbd> <kbd>↓</kbd> Navigate</span><span><kbd>↵</kbd> Open</span><span><kbd>Esc</kbd> Close</span></div>`);
  const input = $('#query'), results = $('#results');
  let active = 0;
  const select = index => { const options = [...results.querySelectorAll('a')]; if (!options.length) return; active = (index + options.length) % options.length; options.forEach((option,i)=>option.setAttribute('aria-selected',String(i===active))); options[active].scrollIntoView({block:'nearest'}); input.setAttribute('aria-activedescendant', options[active].id); };
  const draw = () => {
    const query = input.value.trim().toLowerCase(); let count=0;
    results.innerHTML = sections.map(section => { const matches=section.pages.filter(name => name.toLowerCase().includes(query)); return matches.length ? `<div class="menu-label">${section.name}</div>${matches.map(name=>`<a class="menu-option" id="result-${count++}" role="option" aria-selected="false" href="${href(name)}">${icon(name)}<span class="option-text">${name}</span></a>`).join('')}` : ''; }).join('') || '<div class="empty-state">No matching pages.</div>';
    select(0);
  };
  input.oninput=draw;
  input.onkeydown=event=>{ if (['ArrowDown','ArrowUp'].includes(event.key)) {event.preventDefault();select(active+(event.key==='ArrowDown'?1:-1));} else if(event.key==='Enter'){event.preventDefault();results.querySelectorAll('a')[active]?.click();} };
  results.onclick = event => { if(event.target.closest('a')) palette.close(); };
  draw();input.focus();
}
$('#search').onclick=openSearch;
$('#help').onclick=()=>openModal(`<div class="help-panel"><h2>Workspace shortcuts</h2><div class="shortcut-list"><div>Search workspace <span><kbd>⌘</kbd> <kbd>K</kbd></span></div><div>Toggle sidebar <span><kbd>⌘</kbd> <kbd>B</kbd></span></div><div>Refresh current data <kbd>R</kbd></div><div>Assistant <span>Top bar</span></div><div>Run SQL query <span><kbd>⌘</kbd> <kbd>↵</kbd></span></div><div>SQL suggestions <span><kbd>Ctrl</kbd> <kbd>Space</kbd></span></div><div>Format SQL <span><kbd>⌘</kbd> <kbd>⇧</kbd> <kbd>F</kbd></span></div><div>Close menu <kbd>Esc</kbd></div></div><div class="menu-rule"></div><p class="view-description">Pager connects over your local authenticated SSH workspace. Use the existing terminal interface to manage protected credentials.</p></div>`);
palette.onclick=event=>{if(event.target===palette)palette.close();};
document.addEventListener('keydown',event=>{
  const mod=event.metaKey||event.ctrlKey;
  if (mod && event.key.toLowerCase()==='k') {event.preventDefault();palette.open?palette.close():openSearch();}
  else if(mod && event.key.toLowerCase()==='b') {event.preventDefault();document.body.classList.toggle('fold');}
  else if(event.key==='Escape'){closeMenus();if(document.activeElement?.closest('#assistant-dock')&&!assistantDock.hidden)closeAssistant();}
  else if(!palette.open&&!mod&&event.key.toLowerCase()==='r'&&!event.target.matches('input,textarea,select,[contenteditable]'))refresh(true);
});

function notice(message='') { const element=$('#notice'); element.textContent=message;element.hidden=!message; }
function setConnection(connected, timestamp) {
  document.body.classList.toggle('connected', connected);
  $('#connection-label').textContent=connected?'SSH connected':'SSH gateway unavailable';
  $('#sync').textContent=timestamp?`Snapshot ${time(timestamp)}`: connected?'Ready':'Refresh to retry';
}
window.addEventListener("pager-ssh-connected",()=>setConnection(true,Date.now()));
function displayData() {
  const value = source => cache.get(source)?.value;
  const operations = value('operations');
  const compact = ['Pipeline','Models'].includes(page) ? value('pipeline') : null;
  const detailed = value('analytics');
  // A partial report can omit fields. Keep the compact snapshot for shared fields.
  const analytics = detailed?.complete ? {...compact,...detailed} : {...detailed,...compact};
  return {overview:value('overview'), feeds:value('sources'), edition:value('editions'),
    server:operations?.host, operations:operations?.operations, analytics};
}
function draw() {
  const record = cache.get(sourceFor(page));
  if (!record) return;
  const display = displayData();
  if(page==='Overview'){root.innerHTML=renderOverview(display.overview,display.analytics,!!analyticsRequest);bindOverview(root,display.overview,display.analytics,!!analyticsRequest);}
  else { const saved=typeof captureViewControls==='function'?captureViewControls(root):null;root.innerHTML=renderView(page,display); if(typeof mountViewComponents==='function')mountViewComponents(root,saved,routeOptions); }
  setConnection(true,record.updated);
}
function canRedraw() {
  if(root.querySelector('details[open],[data-row-toggle][aria-expanded="true"]'))return false;
  if(root.contains(document.activeElement))return false;
  return true;
}
function redraw(force=false) {
  if(!force&&root.childElementCount&&!canRedraw()){pendingDraw=true;return;}
  pendingDraw=false;draw();
}
// Keep the current controls and focus intact until a deferred refresh is safe.
for(const event of ['focusout','click','input','change'])root.addEventListener(event,()=>{
  if(pendingDraw)setTimeout(()=>{if(pendingDraw&&canRedraw())redraw();},0);
});
async function enrich(force=false) {
  if(analyticsRequest||(!force&&Date.now()-analyticsCheckedAt<90000))return;
  analyticsCheckedAt=Date.now();
  analyticsRequest=getJSON('/api/views/analytics');
  if(page==='Overview'&&cache.has('overview'))redraw();
  try {
    const value=await analyticsRequest;
    cache.set('analytics',{value,updated:Date.now()});
    if(value?.complete===false&&needsAnalytics(page))notice('The detailed report was partial. Available summary metrics are shown.');
  } catch {
    if(needsAnalytics(page))notice('Detailed diagnostics unavailable. Live summary data remains available.');
  } finally {
    analyticsRequest=null;
    if(needsAnalytics(page)&&cache.has(sourceFor(page)))redraw();
  }
}
function mountSpecial() {
  if(['SQL Editor','Terminal','Administration','Feed management','Job recovery'].includes(page)){
    const adminTab={'Administration':'settings','Feed management':'sources','Job recovery':'jobs'}[page];
    const tool=adminTab?'Administration':page;
    let node=specialPages.get(tool);
    if(!node){
      node=document.createElement('div');node.innerHTML=renderTools(tool,workspace);
      if(adminTab){node.dataset.adminTab=adminTab;node.dataset.source=routeOptions.source||'';node.dataset.group=routeOptions.group||'';}
      specialPages.set(tool,node);root.append(node);bindTools(node,tool,workspace);
    } else {
      root.append(node);
      if(adminTab&&(node.dataset.adminTab!==adminTab||routeOptions.source||routeOptions.group)){node.dataset.adminTab=adminTab;node.dataset.source=routeOptions.source||'';node.dataset.group=routeOptions.group||'';node.dispatchEvent(new Event('pager-admin-tab'));}
    }
    return;
  }
  root.innerHTML=renderDiagnostics();bindDiagnostics(root);loadDiagnostics(root.querySelector('[data-diagnostic-workspace]'));
}
async function refresh(force=true) {
  if (!viewRoutes[page]) {
    if(page==='Diagnostics'){const target=root.querySelector('[data-diagnostic-workspace]');if(target)loadDiagnostics(target);}
    return;
  }
  const token=++generation, selected=page, source=sourceFor(selected), button=$('#refresh');
  button.disabled=true;button.querySelector('span').textContent='Refreshing…';notice();
  if(!root.childElementCount)root.innerHTML='<div class="loading" role="status">Loading workspace data</div>';
  try {
    const value=await getJSON('/api/views/'+source);
    if(token!==generation)return;
    cache.set(source,{value,updated:Date.now()});redraw(force);
    if(needsAnalytics(selected))enrich(force);
  } catch(error) {
    if(token!==generation)return;
    root.querySelector('.loading')?.remove();notice(error.message);setConnection(false);
  } finally { if(token===generation){button.disabled=false;button.querySelector('span').textContent='Refresh';} }
}
function route() {
  if(location.hash==='#Chat')window.history.replaceState(null,'','#Assistant');
  const oldPage=page;if(oldPage)scrollPositions.set(oldPage,window.scrollY);page=getPage();routeOptions=location.hash.includes('?')?Object.fromEntries(new URLSearchParams(location.hash.split('?')[1])):{};generation++;pendingDraw=false;notice();
  if(page==='Assistant'&&oldPage&&oldPage!=='Assistant')previousWorkspace=oldPage;
  if(oldPage==='Assistant'&&assistantNode)assistantContent.append(assistantNode);
  document.body.classList.toggle('assistant-full',page==='Assistant');
  if(page==='Assistant'){hideDock();assistantToggle.setAttribute('aria-label','Return to workspace with assistant panel');assistantToggle.title='Return to workspace with assistant panel';}
  else if(assistantNode){setAssistantPage(page);if(dockWanted)showDock();else hideDock();}
  const section=sections.find(group=>group.pages.includes(page)), group=groupFor(page);
  $('#section-name').textContent=section.name;$('#breadcrumb-current').textContent=page;$('h1').textContent=group?.parent || page;
  document.title=`${page} · Pager`;
  const tabs=$('#workspace-tabs');
  if(typeof mountWorkspaceTabs==='function')mountWorkspaceTabs(tabs,group?.items||[],page,value=>{location.hash='#'+encodeURIComponent(value);});
  for(const anchor of $('nav').querySelectorAll('a'))anchor.setAttribute('aria-current',anchor.dataset.page===(group?.parent||page)?'page':'false');
  const assistantLabel=assistantToggle.querySelector('span');
  if(assistantLabel)assistantLabel.textContent=page==='Assistant'?'Back to workspace':'Assistant';
  if(matchMedia('(max-width:820px)').matches)document.body.classList.remove('fold');
  const button=$('#refresh');button.disabled=false;button.querySelector('span').textContent=page==='Diagnostics'?'Run diagnostics':'Refresh';button.hidden=['SQL Editor','Terminal','Administration','Feed management','Job recovery','Assistant'].includes(page);
  root.replaceChildren();
  if(typeof pruneComponents==='function')pruneComponents();
  if(page==='Assistant'){mountAssistant(root,'full');}
  else if(viewRoutes[page]){const record=cache.get(sourceFor(page));draw();if(!fresh(record))refresh(false);else if(needsAnalytics(page))enrich();}
  else mountSpecial();
  window.scrollTo(0,scrollPositions.get(page)||0);
}
bindViews(root);
if(typeof installPrimitives==='function')installPrimitives(document.body);
window.addEventListener('hashchange',route);
$('#refresh').onclick=()=>refresh(true);
route();
