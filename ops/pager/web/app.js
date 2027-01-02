import { icon } from './icons.js';
import { renderOverview, bindOverview } from './overview.js';
import { renderView, bindViews } from './views.js';
import { renderDiagnostics, bindDiagnostics, loadDiagnostics, renderAssistant, bindAssistant, loadAssistant, setAssistantPage, setAssistantMode } from './diagnostics.js';
import { renderTools, bindTools } from './tools.js';

const $ = selector => document.querySelector(selector);
const root = $('#content');
const sections = [
  {name: 'Workspace', pages: ['Overview']},
  {name: 'Newsroom', pages: ['Pipeline','Sources','Editions','Models']},
  {name: 'Data & compute', pages: ['SQL Editor','Terminal','Operations']},
  {name: 'Investigation', pages: ['Diagnostics','Assistant']}
];
const pages = sections.flatMap(section => section.pages);
const viewRoutes = {Overview:'overview', Pipeline:'pipeline', Sources:'sources', Editions:'editions', Models:'models', Operations:'operations'};
const data = {}, loaded = new Set(), updated = new Map();
let workspace = {}, page, generation = 0, analyticsLoading = false, analyticsCheckedAt = 0;
const palette = $('#dialog');
const esc = value => String(value ?? '').replace(/[&<>"']/g, c => ({'&':'&amp;','<':'&lt;','>':'&gt;','"':'&quot;',"'":'&#39;'}[c]));
const href = name => '#' + encodeURIComponent(name);
const time = value => new Date(value).toLocaleTimeString([], {hour:'2-digit', minute:'2-digit'});
const getPage = () => { try { return pages.find(name => name === decodeURIComponent(location.hash.slice(1))) || 'Overview'; } catch { return 'Overview'; } };

$('nav').innerHTML = sections.map(section => `<div class="nav-section">${section.name}</div>${section.pages.map(name => `<a href="${href(name)}" data-page="${name}">${icon(name)}<span>${name}</span></a>`).join('')}`).join('');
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
  $('#resource-menu').innerHTML = `<div class="menu-label">Connected workspace</div><a class="menu-option" href="#Operations">${icon('server',18)}<span class="option-text"><span class="option-title">Newsroom VPS</span><small>${esc(host)}</small></span>${icon('check',14)}</a><div class="menu-rule"></div><div class="menu-label">Resources</div><a class="menu-option" href="${href('SQL Editor')}">${icon('SQL Editor',18)}<span class="option-text"><span class="option-title">Newsroom data</span><small>SQL workspace</small></span>${icon('arrow',13)}</a><a class="menu-option" href="#Terminal">${icon('Terminal',18)}<span class="option-text"><span class="option-title">Azure CLI & SSH</span><small>Workstation and server</small></span>${icon('arrow',13)}</a><button class="menu-option" data-open-assistant>${icon('Chat',18)}<span class="option-text"><span class="option-title">Codex assistant</span><small>Newsroom analysis</small></span>${icon('arrow',13)}</button>`;
}
renderResource();
async function getJSON(path) {
  const response = await window.pagerFetch(path, {cache:'no-store'});
  const result = await response.json().catch(() => ({}));
  if (!response.ok) throw new Error(result.error || 'Unable to load data from Pager.');
  return result.data;
}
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
$('#help').onclick=()=>openModal(`<div class="help-panel"><h2>Workspace shortcuts</h2><div class="shortcut-list"><div>Search workspace <span><kbd>⌘</kbd> <kbd>K</kbd></span></div><div>Toggle sidebar <span><kbd>⌘</kbd> <kbd>B</kbd></span></div><div>Refresh current data <kbd>R</kbd></div><div>Assistant <span>Top bar</span></div><div>Run SQL query <span><kbd>⌘</kbd> <kbd>↵</kbd></span></div><div>Close menu <kbd>Esc</kbd></div></div><div class="menu-rule"></div><p class="view-description">Pager connects over your local authenticated SSH workspace. Use the existing terminal interface to manage protected credentials.</p></div>`);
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
function mergedAnalytics() {
  return data.analytics?.complete ? {...data.compact,...data.analytics} : {...data.analytics,...data.compact};
}
function draw() {
  if (!loaded.has(page)) return;
  const analytics=mergedAnalytics(), display={...data,analytics};
  if(page==='Overview'){root.innerHTML=renderOverview(data.overview,analytics,analyticsLoading);bindOverview(root,data.overview,analytics,analyticsLoading);}
  else root.innerHTML=renderView(page,display);
  setConnection(true,updated.get(page));
}
function canRedraw() {
  const activeTab=root.querySelector('[data-table-tab][aria-selected="true"]');
  if(activeTab&&activeTab!==root.querySelector('[data-table-tab]'))return false;
  if(root.querySelector('details[open],[data-row-toggle][aria-expanded="true"]'))return false;
  return ![...root.querySelectorAll('[data-table-search],[data-column-filter]')].some(element=>element.value);
}
async function enrich(force=false) {
  if(analyticsLoading||(!force&&Date.now()-analyticsCheckedAt<90000))return;
  analyticsLoading=true;analyticsCheckedAt=Date.now();
  if(page==='Overview'&&loaded.has(page))draw();
  try { data.analytics=await getJSON('/api/views/analytics'); if(data.analytics?.complete===false&&viewRoutes[page])notice('The detailed report was partial. Available summary metrics are shown.'); }
  catch { if(viewRoutes[page])notice('Detailed diagnostics unavailable. Live summary data remains available.'); }
  finally {
    analyticsLoading=false;
    if(page==='Overview'&&loaded.has(page))draw();
    else if(['Pipeline','Models','Operations','Editions'].includes(page)&&loaded.has(page)&&canRedraw())draw();
  }
}
function mountSpecial() {
  if(['SQL Editor','Terminal'].includes(page)){root.innerHTML=renderTools(page,workspace);bindTools(root,page,workspace);return;}
  root.innerHTML=renderDiagnostics();bindDiagnostics(root);loadDiagnostics(root.querySelector('[data-diagnostic-workspace]'));
}
async function refresh(force=true) {
  if (!viewRoutes[page]) {
    if(page==='Diagnostics'){const target=root.querySelector('[data-diagnostic-workspace]');if(target)loadDiagnostics(target);}
    return;
  }
  const token=++generation, selected=page, button=$('#refresh');
  button.disabled=true;button.querySelector('span').textContent='Refreshing…';notice();
  if(!root.childElementCount)root.innerHTML='<div class="loading" role="status">Loading workspace data</div>';
  try {
    const result=await getJSON('/api/views/'+viewRoutes[selected]);
    if(token!==generation)return;
    if(selected==='Overview')data.overview=result;
    else if(selected==='Sources')data.feeds=result;
    else if(selected==='Editions')data.edition=result;
    else if(selected==='Operations'){data.server=result.host;data.operations=result.operations;}
    else data.compact=result;
    loaded.add(selected);updated.set(selected,Date.now());draw();
    if(['Overview','Pipeline','Models','Operations','Editions'].includes(selected))enrich(force);
  } catch(error) {
    if(token!==generation)return;
    root.querySelector('.loading')?.remove();notice(error.message);setConnection(false);
  } finally { if(token===generation){button.disabled=false;button.querySelector('span').textContent='Refresh';} }
}
function route() {
  if(location.hash==='#Chat')window.history.replaceState(null,'','#Assistant');
  const oldPage=page;page=getPage();generation++;notice();
  if(page==='Assistant'&&oldPage&&oldPage!=='Assistant')previousWorkspace=oldPage;
  if(oldPage==='Assistant'&&assistantNode)assistantContent.append(assistantNode);
  document.body.classList.toggle('assistant-full',page==='Assistant');
  if(page==='Assistant'){hideDock();assistantToggle.setAttribute('aria-label','Return to workspace with assistant panel');assistantToggle.title='Return to workspace with assistant panel';}
  else if(assistantNode){setAssistantPage(page);if(dockWanted)showDock();else hideDock();}
  const section=sections.find(group=>group.pages.includes(page));
  $('#section-name').textContent=section.name;$('#breadcrumb-current').textContent=page;$('h1').textContent=page;
  document.title=`${page} · Pager`;
  for(const anchor of $('nav').querySelectorAll('a'))anchor.setAttribute('aria-current',anchor.dataset.page===page?'page':'false');
  if(matchMedia('(max-width:820px)').matches)document.body.classList.remove('fold');
  const button=$('#refresh');button.disabled=false;button.querySelector('span').textContent=page==='Diagnostics'?'Run diagnostics':'Refresh';button.hidden=['SQL Editor','Terminal','Assistant'].includes(page);
  root.replaceChildren();
  if(page==='Assistant'){mountAssistant(root,'full');}
  else if(viewRoutes[page]){draw();if(!loaded.has(page))refresh(false);}
  else mountSpecial();
  window.scrollTo(0,0);
}
bindViews(root);
window.addEventListener('hashchange',route);
$('#refresh').onclick=()=>refresh(true);
route();
