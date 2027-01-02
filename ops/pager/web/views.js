// Read-only tables. Every value received from the server is escaped before it enters markup.
import { icon, escapeHTML as esc } from './icons.js';
import { badge, mountMoreTabs, pruneComponents } from './ui.js';
const arr = value => Array.isArray(value) ? value : [];
const obj = value => value && typeof value === 'object' && !Array.isArray(value) ? value : {};
const human = value => String(value ?? '').replace(/([a-z])([A-Z])/g, '$1 $2')
  .replace(/[_-]+/g, ' ').replace(/^./, c => c.toUpperCase());
const missing = value => value == null || value === '';
const num = value => typeof value === 'number' && Number.isFinite(value)
  ? value.toLocaleString('en-US', {maximumFractionDigits: 2}) : String(value ?? '');
const plain = value => {
  if (missing(value)) return '—';
  if (typeof value === 'number') return num(value);
  if (typeof value === 'boolean') return value ? 'Yes' : 'No';
  if (Array.isArray(value)) return value.length ? value.map(plain).join(', ') : 'None';
  if (typeof value === 'object') return JSON.stringify(value);
  return String(value);
};
function dateText(value) {
  if (missing(value)) return '—';
  const date = new Date(value);
  if (!Number.isFinite(date.getTime())) return plain(value);
  const options = {month:'short', day:'numeric', hour:'2-digit', minute:'2-digit', hourCycle:'h23', timeZone:'UTC', timeZoneName:'short'};
  if (date.getUTCFullYear() !== new Date().getUTCFullYear()) options.year = 'numeric';
  return new Intl.DateTimeFormat('en-US', options).format(date);
}
function bytes(value) {
  if (typeof value !== 'number' || !Number.isFinite(value)) return plain(value);
  const units = ['B','KB','MB','GB','TB'];
  const unit = Math.min(units.length - 1, Math.floor(Math.log(Math.max(1,value)) / Math.log(1024)));
  return num(value / 1024 ** unit) + ' ' + units[unit];
}
function duration(value) {
  if (typeof value !== 'number' || !Number.isFinite(value)) return plain(value);
  if (value < 60) return num(value) + ' s';
  if (value < 3600) return num(Math.floor(value / 60)) + ' min';
  if (value < 86400) return num(Math.floor(value / 3600)) + ' h';
  return num(Math.floor(value / 86400)) + ' d';
}
const stateNames = {
  ok:'Healthy', error:'Error', unpolled:'Unpolled', disabled:'Disabled',
  succeeded:'Succeeded', failed:'Failed', deferred:'Deferred', running:'Running',
  pending:'Pending', held:'Held', accepted:'Accepted', rejected:'Rejected',
  published:'Published', active:'Active', inactive:'Inactive', success:'Success',
  activated:'Activated', activation_failed:'Activation failed', rolled_back:'Rolled back'
};
const stateName = value => stateNames[String(value ?? '').toLowerCase()] || (missing(value) ? 'Unknown' : human(value));
function tone(value) {
  const v = String(value ?? '').toLowerCase();
  if (['ok','healthy','succeeded','success','published','active','accepted','approved','activated','complete'].includes(v)) return 'good';
  if (['error','failed','failure','unhealthy','rejected','activation_failed','rollback_failed','blocked'].includes(v)) return 'bad';
  if (['held','deferred','pending','paused','shadow','backoff','expired','warning','disabled','unpolled','rolled_back','quarantined','attention'].includes(v)) return 'warn';
  return 'neutral';
}
const get = (row, accessor) => typeof accessor === 'function' ? accessor(row) : row[accessor];
const col = (title, key, kind = 'text', extra = {}) => ({title, key, kind, ...extra});
const filter = (title, key, format = plain) => ({title, key, format});
const section = (id, title, rows, columns, filters = []) => ({
  id, title, rows:arr(rows).map(v => v && typeof v === 'object' && !Array.isArray(v) ? v : {value:v}),
  columns, filters
});
function format(kind, value) {
  if (kind === 'date') return dateText(value);
  if (kind === 'bytes') return bytes(value);
  if (kind === 'duration') return duration(value);
  if (kind === 'ms') return typeof value === 'number' && value >= 1000 ? duration(value/1000) : missing(value) ? '—' : num(value) + ' ms';
  if (kind === 'seconds') return duration(value);
  if (kind === 'state') return stateName(value);
  if (kind === 'label') return missing(value) ? '—' : human(value);
  return plain(value);
}
function orderValue(kind, value) {
  if (missing(value)) return '';
  if (kind === 'date') {
    const time = new Date(value).getTime();
    if (Number.isFinite(time)) return time;
  }
  return typeof value === 'number' ? value : format(kind, value);
}
function fieldList(entries) {
  return `<div class="record-fields">${entries.map(([key,value]) => `<div class="record-field"><span>${esc(human(key))}</span>${
    value && typeof value === 'object' && !Array.isArray(value) ? `<pre>${esc(JSON.stringify(value, null, 2))}</pre>` : `<strong>${esc(plain(value))}</strong>`
  }</div>`).join('')}</div>`;
}
function details(row, isFeed) {
  const health = obj(row.health);
  const summary = isFeed ? [
    ['Health', stateName(healthState(row))],
    ['Reason', human(health.error_code || health.current_reason || health.reason_code || health.last_error || health.error)],
    ['Consecutive failures', health.consecutive_failures],
    ['Last success', dateText(health.succeeded_at)],
    ['Next poll', dateText(health.next_poll_at || health.next_due_at)]
  ].filter(([,value])=>!missing(value)) : [];
  return `<div class="record-detail">
    <div class="record-detail-head"><strong>${isFeed ? 'Feed health' : 'Record details'}</strong><div class="record-actions">${isFeed ? `<a class="button-secondary" href="#Feed%20management?source=${encodeURIComponent(row.id)}">Manage feed</a>`:''}<button type="button" class="detail-close" data-detail-close aria-label="Close record details">${icon('close')}</button></div></div>
    ${isFeed ? `${fieldList(summary)}<details class="record-advanced"><summary>Full feed record</summary>${fieldList(Object.entries(row))}</details>` : fieldList(Object.entries(row))}</div>`;
}
function quotaCell(value, limit) {
  if (missing(value) && missing(limit)) return '—';
  const known = Number.isFinite(limit) && limit > 0 && Number.isFinite(value);
  const fraction = known ? Math.min(100, Math.max(0, 100*value/limit)) : 0;
  const state = known && value >= limit ? 'bad' : known && fraction >= 80 ? 'warn' : 'neutral';
  return `<div class="quota-cell" data-tone="${state}"><div><strong>${esc(plain(value))}</strong><span> / ${esc(plain(limit))}</span>${state==='bad'?'<span class="quota-exhausted" title="Recorded configured call budget exhausted">Limit reached</span>':''}</div>${known?`<div class="quota-track" role="progressbar" aria-label="${esc(plain(value))} of ${esc(plain(limit))} calls" aria-valuenow="${Math.round(fraction)}" aria-valuemin="0" aria-valuemax="100"><i style="width:${fraction}%"></i></div>`:''}</div>`;
}
function cell(row, column, index, id) {
  const value = get(row, column.key);
  const sort = orderValue(column.kind, value);
  const attr = ` data-order="${esc(sort)}" data-order-kind="${typeof sort === 'number' ? 'number' : 'text'}"`;
  if (index === 0) {
    const sub = column.sub ? get(row, column.sub) : null;
    return `<td class="name-cell"${attr}><button class="table-name" type="button" data-row-toggle aria-expanded="false" aria-controls="${id}">${icon('right')}<span><strong>${esc(format(column.kind, value))}</strong>${
      missing(sub) ? '' : `<small>${esc(plain(sub))}</small>`
    }</span></button></td>`;
  }
  if (column.kind === 'state') {
    return `<td${attr}>${badge(stateName(value),tone(value))}</td>`;
  }
  if (column.kind === 'issueLink') {const destination=issueDestination(value);return `<td${attr}><a class="issue-link" href="#${destination.route}">${esc(destination.label)} ${icon('arrow',13)}</a></td>`;}
  if (column.kind === 'quota') return `<td${attr}>${quotaCell(value,get(row,column.limit))}</td>`;
  const classes = ['number','bytes','duration','ms','seconds'].includes(column.kind) ? ' class="numeric-cell"' : '';
  const title = column.kind === 'date' && !missing(value) ? ` title="${esc(value)}"` : '';
  return `<td${classes}${attr}${title}>${esc(format(column.kind, value))}</td>`;
}
function uniqueValues(rows, key) {
  return [...new Set(rows.map(row => get(row, key)).filter(v => !missing(v)).map(String))]
    .sort((a,b) => a.localeCompare(b, 'en', {numeric:true, sensitivity:'base'}));
}
function tablePanel(view, s, active) {
  const id = view.toLowerCase() + '-' + s.id;
  const filterValues = s.filters.map((f,i) => s.id==='registry'&&i===0 ? [...new Set(['ok','error','disabled','unpolled',...uniqueValues(s.rows,f.key)])] : uniqueValues(s.rows, f.key));
  const filters = s.filters.length ? `<details class="filter-menu">
    <summary>${icon('filter')}<span>Filters</span><b data-filter-badge hidden></b></summary>
    <div class="filter-popover"><div class="filter-heading"><strong>Filter records</strong><button type="button" data-clear-filters>Clear all</button></div>
    ${s.filters.map((f,i) => `<label>${esc(f.title)}<select data-column-filter="${i}"><option value="">All</option>${filterValues[i].map(v => `<option value="${esc(v)}">${esc(f.format(v))}</option>`).join('')}</select></label>`).join('')}</div>
  </details>` : '';
  const rows = s.rows.map((row, i) => {
    const detailId = `${id}-detail-${i}`;
    const visibleText = s.columns.map(c => format(c.kind, get(row,c.key)));
    const filterText = s.filters.map(f => f.format(get(row,f.key)));
    const search = [JSON.stringify(row), ...visibleText, ...filterText].join(' ').toLowerCase();
    const filterAttrs = s.filters.map((f,j) => ` data-filter-${j}="${esc(get(row,f.key) ?? '')}"`).join('');
    return `<tr data-table-row data-index="${i}" data-search="${esc(search)}" data-record="${esc(JSON.stringify(row))}"${filterAttrs}${i >= 15 ? ' hidden' : ''}>
      ${s.columns.map((c,j) => cell(row,c,j,detailId)).join('')}</tr>
      <tr class="detail-row" id="${detailId}" hidden><td colspan="${s.columns.length}"></td></tr>`;
  }).join('');
  const count = s.rows.length;
  return `<section class="data-panel" id="${id}-panel" role="tabpanel" aria-labelledby="${id}-tab" data-table-panel${active ? '' : ' hidden'}>
    <div class="table-tools">
      <label class="table-search">${icon('search')}<span class="sr-only">Search ${esc(s.title)}</span>
        <input type="search" data-table-search placeholder="Search ${esc(s.title.toLowerCase())}"></label>
      ${s.id==='registry'?`<div class="quick-filters" role="group" aria-label="Source health">${[['','All'],['ok','Healthy'],['error','Errors'],['disabled','Disabled']].map(([value,label])=>`<button class="button-quiet" data-health-filter="${value}" aria-pressed="${value===''}">${label}</button>`).join('')}</div>`:''}
      <div class="table-options">${filters}</div>
    </div>
    <div class="table-scroll"><table class="data-table">
      <thead><tr>${s.columns.map((c,i) => `<th scope="col" aria-sort="none"${['number','bytes','duration','ms','seconds'].includes(c.kind) ? ' class="numeric-heading"' : ''}><button type="button" data-sort="${i}">${esc(c.title)}${icon('sort')}</button></th>`).join('')}</tr></thead>
      <tbody>${rows}<tr class="table-empty"${count ? ' hidden' : ''}><td colspan="${s.columns.length}">No records available.</td></tr></tbody>
    </table></div>
    <div class="table-footer"><span data-table-count aria-live="polite">${count ? `1–${Math.min(15,count)} of ${num(count)} records` : '0 records'}</span>
      <div class="table-pagination"${count <= 10 ? ' hidden' : ''}><label>Rows <select data-page-size aria-label="Rows per page"><option value="10">10</option><option value="15" selected>15</option><option value="25">25</option><option value="50">50</option></select></label>
      <button type="button" data-page-prev disabled aria-label="Previous page">${icon('left')}</button>
      <span data-page-number>1 / ${Math.max(1,Math.ceil(count/15))}</span>
      <button type="button" data-page-next${count <= 15 ? ' disabled' : ''} aria-label="Next page">${icon('right')}</button></div>
    </div>
  </section>`;
}
function metric(title, value, note = '') {
  return `<div class="metric-card"><span class="metric-label">${esc(title)}</span><strong class="metric-value">${esc(plain(value))}</strong>${note ? `<small>${esc(note)}</small>` : ''}</div>`;
}
function view(title, description, metrics, sections) {
  const first = sections[0];
  const primary = sections.slice(0,3);
  const more = sections.slice(3).map(s=>({value:s.id,label:s.title,count:s.rows.length}));
  const action = title==='Sources'?'<a class="button-secondary admin-table-link" href="#Feed%20management">Manage feeds</a>':title==='Models'?'<a class="button-secondary admin-table-link" href="#Administration?group=Models">Configure models</a>':'';
  const windowText = description.match(/over the last [\d,]+ hours/)?.[0];
  return `<div class="secondary-view">
    ${metrics.length ? `<div class="metric-grid" data-metric-count="${metrics.length}">${metrics.map(m => metric(...m)).join('')}</div>` : ''}
    <div class="table-workspace">
      <div class="data-panel-head" ${sections.length>1?'hidden':''}>
        <div><h2 data-panel-title>${esc(first.title)}</h2></div>${action}
      </div>
      ${sections.length > 1 ? `<div class="table-tabs" role="tablist" aria-label="${esc(title)} records">${sections.map((s,i) => {
        const id = title.toLowerCase() + '-' + s.id;
        return `<button type="button" id="${id}-tab" role="tab" aria-controls="${id}-panel" aria-selected="${i===0}" tabindex="${i===0?0:-1}" data-table-tab="${s.id}" data-panel-title-text="${esc(s.title)}"${primary.includes(s)?'':' hidden data-extra-tab'}>${esc(s.title)}<span>${num(s.rows.length)}</span></button>`;
      }).join('')}${more.length?`<div class="table-more" data-more-tabs="${esc(JSON.stringify(more))}"></div>`:''}${windowText?`<span class="table-window">${esc(title==='Models' ? windowText.replace('over the last','Usage · last') : windowText.replace('over the last','Activity · last'))}</span>`:''}${title==='Models'?action:''}</div>` : ''}
      ${sections.map((s,i) => {
        const panel = tablePanel(title,s,i===0);
        return sections.length===1?panel.replace('role="tabpanel" aria-labelledby="'+title.toLowerCase()+'-'+s.id+'-tab"', 'role="region" aria-label="'+esc(s.title)+'"'):panel;
      }).join('')}
    </div>
  </div>`;
}

const healthState = f => f.enabled === false ? 'disabled' : obj(f.health).state || 'unpolled';
const evidence = f => f.body_retrieval_allowed && f.body_model_allowed && f.article_evidence_allowed
  ? 'Full evidence' : f.feed_brief_allowed ? 'Brief only' : 'Discovery only';
function sources(data) {
  const feeds = arr(data.feeds);
  const enabled = feeds.filter(f => f.enabled !== false);
  const sourceTable = section('registry','Source registry',feeds,[
    col('Publisher', r => r.publisher || r.id || 'Unnamed source','text',{sub:'id'}),
    col('Section','section','label'), col('Health',healthState,'state'),
    col('Evidence access',evidence), col('Poll interval (min)','poll_minutes','number'),
    col('Last success',r => obj(r.health).succeeded_at,'date')
  ], [filter('Health',healthState,stateName), filter('Section','section',human), filter('Evidence access',evidence)]);
  return view('Sources','Publisher registry, evidence permissions and polling health.',[
    ['Sources',feeds.length],
    ['Healthy',enabled.filter(f => healthState(f) === 'ok').length],
    ['Errors',enabled.filter(f => healthState(f) === 'error').length]
  ],[sourceTable]);
}
function editions(data) {
  const e = obj(data.edition), a = obj(data.analytics);
  const plans = arr(e.plans || a.recentPlans), inventory = arr(e.inventory || a.inventory);
  const publications = arr(a.recentPublications);
  const capacity = r => obj(obj(r.detail).capacity || r.capacity);
  const sections = [
    section('plans','Edition plans',plans,[
      col('Edition slot','slot','date',{sub:'id'}), col('State','state','state'),
      col('Requested',r => capacity(r).requested,'number'), col('Fresh approved',r => capacity(r).approvedNew,'number'),
      col('Plan shortfall',r => capacity(r).shortfall,'number'), col('Updated','updated_at','date')
    ],[filter('State','state',stateName)]),
    section('inventory','Story inventory',inventory,[
      col('Edition slot','edition_slot','date'), col('Status','status','state'), col('Stories','stories','number'),
      col('Past deadline','past_deadline','number')
    ],[filter('Status','status',stateName)])
  ];
  if (Array.isArray(a.recentPublications)) sections.push(section('publications',a.windowHours ? `Publications · ${num(a.windowHours)}h` : 'Recent publications',publications,[
    col('Scheduled','scheduled_at','date'), col('Published','published_at','date'),
    col('Referenced articles','referenced_articles','number'), col('Available articles','currently_available','number')
  ]));
  const c = capacity(plans[0] || {});
  return view('Editions','Edition plans, story inventory and publication history.',[
    ['Recent plans',plans.length], ['Inventory stories',inventory.reduce((n,r) => n+(Number(r.stories)||0),0)],
    ['Latest fresh approvals',Number.isFinite(c.approvedNew)&&Number.isFinite(c.requested)?`${num(c.approvedNew)} / ${num(c.requested)}`:c.approvedNew]
  ],sections);
}
function pipeline(data) {
  const a = obj(data.analytics), stages = arr(a.stages), jobs = arr(a.jobs), attempts = arr(a.jobAttempts);
  const polls = arr(a.complete ? a.feeds : a.feedOutcomes || a.feeds);
  const problems = arr(a.recentStageProblems);
  const sections = [
    section('stages','Stage activity',stages,[
      col('Stage','stage','label'), col('Outcome','outcome','state'), col('Reason','reason','label'),
      col('Runs','runs','number'), col('P95 duration','p95_ms','ms'), col('Last started',r => r.last_start || r.last_started_at,'date')
    ],[filter('Stage','stage',human),filter('Outcome','outcome',stateName)]),
    section('polls','Feed polling',polls,[
      col('Outcome','outcome','state'), col('Reason','reason','label'), col('Attempts','attempts','number'),
      col('Sources','sources','number'), col('Fetched','fetched','number'), col('Inserted','inserted','number'),
      col('P95 duration','p95_seconds','seconds')
    ],[filter('Outcome','outcome',stateName)])
  ];
  if (Array.isArray(a.jobs)) sections.push(section('jobs','Job queues',jobs,[
    col('Kind','kind','label'), col('State','state','state'), col('Jobs','jobs','number'), col('Failures','failures','number'),
    col('Due','due','number'), col('Expired','expired','number'), col('Oldest due','oldest_due','date')
  ],[filter('Kind','kind',human),filter('State','state',stateName)]));
  else if (Array.isArray(a.jobAttempts)) sections.push(section('attempts','Job attempts',attempts,[
    col('Outcome','outcome','state'), col('Attempts','attempts','number'), col('P95 duration','p95_ms','ms')
  ],[filter('Outcome','outcome',stateName)]));
  if (Array.isArray(a.recentStageProblems)) sections.push(section('problems','Stage problems',problems,[
    col('Stage','stage','label',{sub:'id'}), col('Outcome','outcome','state'), col('Reason','reason','label'),
    col('Started','started_at','date'), col('Operational failures','operational_failures','number')
  ],[filter('Stage','stage',human),filter('Outcome','outcome',stateName)]));
  if (Array.isArray(a.evidenceHolds)) sections.push(section('holds','Evidence holds',a.evidenceHolds,[
    col('Edition slot','edition_slot','date'), col('Held','held','number'), col('No usable reports','no_usable_reports','number'),
    col('One usable report','one_usable_report','number'), col('Briefs only','briefs_only','number'), col('Review independence','review_independence','number')
  ]));
  if (Array.isArray(a.publisherPages)) sections.push(section('pages','Page retrieval',a.publisherPages,[
    col('Source','source_id'), col('Reports','reports','number'), col('Full articles','full_articles','number'),
    col('Feed dispatches','feed_dispatches','number'), col('Incomplete','incomplete','number'),
    col('Restricted','restricted','number'), col('Crawler disallowed','crawler_disallowed','number')
  ],[filter('Source','source_id')]));
  if (Array.isArray(a.jobReasons)) sections.push(section('reasons','Job reasons',a.jobReasons,[
    col('Reason','reason','label'), col('State','state','state'), col('Jobs','jobs','number')
  ],[filter('State','state',stateName)]));
  if (Array.isArray(a.feedClaims)) sections.push(section('claims','Feed claims',a.feedClaims,[
    col('Outcome','outcome','state'), col('Attempts','attempts','number'), col('Latest','latest','date')
  ],[filter('Outcome','outcome',stateName)]));
  const priority=['stages','jobs','holds'];
  sections.sort((a,b)=>(priority.indexOf(a.id)<0?99:priority.indexOf(a.id))-(priority.indexOf(b.id)<0?99:priority.indexOf(b.id)));
  return view('Pipeline',`Stage activity and work queues${a.windowHours ? ' over the last '+num(a.windowHours)+' hours' : ''}.`,[
    ['Stage runs',stages.reduce((n,r)=>n+(Number(r.runs)||0),0)], ['Failed runs',stages.filter(r=>r.outcome==='failed').reduce((n,r)=>n+(Number(r.runs)||0),0)],
    ['Deferred runs',stages.filter(r=>r.outcome==='deferred').reduce((n,r)=>n+(Number(r.runs)||0),0)]
  ],sections);
}
function models(data) {
  const a = obj(data.analytics), calls = arr(a.models), quotas = arr(a.quotas), deferrals = arr(a.modelDeferrals);
  const sections = [section('usage','Model usage',calls,[
    col('Role','role','label',{sub:'model'}), col('Lifecycle','lifecycle','state'), col('Reason','reason','label'),
    col('Calls','calls','number'), col('Accepted decisions','accepted_decisions','number'),
    col('P95 duration','p95_ms','ms'), col('Last call','last_call','date')
  ],[filter('Role','role',human),filter('Model','model'),filter('Lifecycle','lifecycle',stateName)])];
  if (Array.isArray(a.quotas)) sections.push(section('quotas','Provider quotas',quotas,[
    col('Model','model'), col('Calls · last minute','last_minute','quota',{limit:'last_minute_limit'}),
    col('Calls · Pacific day','pacific_day','quota',{limit:'last_daily_limit'}),
    col('Calls · Pacific half-day',r=>r.model?.endsWith('-lite')?r.pacific_half_day:null,'quota',{limit:r=>r.model?.endsWith('-lite')&&Number.isFinite(r.last_daily_limit)?Math.max(1,Math.floor(r.last_daily_limit/2)):null}),
    col('Rate limits · 48h','rate_limited_48h','number'), col('Retry until','retry_until','date')
  ],[filter('Model','model')]));
  if (Array.isArray(a.modelDeferrals)) sections.push(section('deferrals','Deferrals',deferrals,[
    col('Role','role','label',{sub:'model'}), col('Reason','reason_code','label'), col('Attempts','attempts','number'),
    col('Last deferred','last_deferred','date'), col('Max retry','max_retry_seconds','seconds')
  ],[filter('Role','role',human),filter('Model','model'),filter('Reason','reason_code',human)]));
  if (Array.isArray(a.httpStatuses)) sections.push(section('http','HTTP responses',a.httpStatuses,[
    col('Role','role','label',{sub:'model'}), col('HTTP status','http_status','number'), col('Calls','calls','number')
  ],[filter('Role','role',human),filter('Model','model')]));
  const priority=['quotas','usage','deferrals'];
  sections.sort((a,b)=>(priority.indexOf(a.id)<0?99:priority.indexOf(a.id))-(priority.indexOf(b.id)<0?99:priority.indexOf(b.id)));
  return view('Models',`Model usage, quotas and provider deferrals${a.windowHours ? ' over the last '+num(a.windowHours)+' hours' : ''}.`,[
    ['Calls in window',calls.reduce((n,r) => n+(Number(r.calls)||0),0)], ['Accepted decisions',calls.reduce((n,r)=>n+(Number(r.accepted_decisions)||0),0)],
    ['Deferrals',Array.isArray(a.modelDeferrals) ? deferrals.reduce((n,r)=>n+(Number(r.attempts)||0),0) : null]
  ],sections);
}
export function issueDestination(code) {
  if (/edition_limit/.test(code)) return {route:'Models?records=deferrals',label:'Model deferrals'};
  if (/model|limit|quota|provider/.test(code)) return {route:'Models',label:'Models & quotas'};
  if (/feed_claim/.test(code)) return {route:'Pipeline?records=claims',label:'Feed claims'};
  if (/feed/.test(code)) return {route:'Sources?health=error',label:'Feed health'};
  if (/held_job/.test(code)) return {route:'Pipeline?records=jobs',label:'Job queues'};
  if (/held|edition|publication/.test(code)) return {route:'Diagnostics',label:'Edition diagnostics'};
  if (/stage|lease|stale_run/.test(code)) return {route:'Pipeline?records=problems',label:'Stage problems'};
  if (/index|database/.test(code)) return {route:'Operations?records=database',label:'Database'};
  return {route:'Operations?records=host',label:'Host status'};
}
export function issueLabel(code, hours) {
  return code === 'no_publication' && Number.isFinite(hours) ? `No publication · last ${num(hours)}h` : human(code);
}
function operations(data) {
  const a = obj(data.analytics), host = obj(data.server || a.server), services = obj(host.services);
  const db = obj(a.database), issues = arr(a.issues), releases = arr(host.releaseEvents);
  const hostRows = Object.entries(host).filter(([k]) => !['services','releaseEvents'].includes(k)).map(([name,value]) => ({name,value}));
  const serviceRows = Object.entries(services).map(([name,result]) => ({name,result}));
  const dbRows = Object.entries(db).map(([name,value]) => ({name,value}));
  const issueRows = issues.map(v => typeof v === 'string' ? {code:v} : obj(v));
  const operationRows = arr(obj(data.operations).rows);
  const hostSummary = value => value && typeof value === 'object' && !Array.isArray(value)
    ? Object.entries(value).map(([key,entry]) => human(key)+' '+plain(entry)).join(' · ') : value;
  const sections = [
    ...(Array.isArray(a.issues) ? [section('issues','Diagnostic issues',issueRows,[
      col('Issue',r=>issueLabel(r.code,a.windowHours)), col('Investigate','code','issueLink')
    ])] : []),
    section('host','Host status',hostRows,[col('Signal','name','label'),col('Value',r => hostSummary(r.value))]),
    section('services','Services',serviceRows,[col('Service','name'),col('Result','result','state')],[filter('Result','result',stateName)]),
    section('database','Database',dbRows,[
      col('Metric','name','label'), col('Value',r => r.name.includes('bytes') && typeof r.value === 'number' ? bytes(r.value) : r.value)
    ]),
    section('tables','Operational tables',a.largestOperationalTables,[
      col('Table','name'), col('Size','bytes','bytes'), col('Live rows · est.','live_rows_estimate','number'),
      col('Dead rows · est.','dead_rows_estimate','number'), col('Last autovacuum','last_autovacuum','date')
    ]),
    section('releases','Release events',releases,[
      col('Event','event','state',{sub:'commit'}), col('Time','time','date')
    ],[filter('Event','event',stateName)]),
    section('operations','Recent operations',operationRows,[
      col('Kind','kind','label',{sub:'id'}), col('State','state','state'), col('Actor','actor'),
      col('Attempts','attempts','number'), col('Requested','requested_at','date'), col('Finished','finished_at','date')
    ],[filter('Kind','kind',human),filter('State','state',stateName)])
  ];
  const priority=['services','host','issues'];
  sections.sort((a,b)=>(priority.indexOf(a.id)<0?99:priority.indexOf(a.id))-(priority.indexOf(b.id)<0?99:priority.indexOf(b.id)));
  return view('Operations','Host health, database diagnostics, releases and recent administrative operations.',[
    ['Diagnostic issues',Array.isArray(a.issues) ? issues.length : null],
    ['Ingress status',host.ingressStatus], ['Backup age',duration(obj(host.backup).latestAgeSeconds)],
    ['Service failures',Object.values(services).filter(value=>['failed','failure','error','exit-code','inactive'].includes(value)).length]
  ],sections);
}
const renderers = {Sources:sources, Editions:editions, Pipeline:pipeline, Models:models, Operations:operations};
export function renderView(page, data = {}) {
  return renderers[page] ? renderers[page](obj(data)) : '';
}

// Table interaction is delegated to a stable container, so it survives view refreshes.
const bound = new WeakSet();
const states = new WeakMap();
function stateFor(panel) {
  if (!states.has(panel)) states.set(panel, {page:1, size:15, sort:-1, direction:1});
  return states.get(panel);
}
function update(panel, resetPage = false) {
  if (!panel) return;
  const state = stateFor(panel);
  if (resetPage) state.page = 1;
  const query = (panel.querySelector('[data-table-search]')?.value || '').trim().toLowerCase();
  const filters = [...panel.querySelectorAll('[data-column-filter]')].map(el => el.value);
  const rows = [...panel.querySelectorAll('[data-table-row]')];
  const matches = rows.filter(row => (!query || row.dataset.search.includes(query)) &&
    filters.every((value,i) => !value || row.getAttribute('data-filter-'+i) === value));
  if (state.sort >= 0) {
    matches.sort((a,b) => {
      const ac = a.children[state.sort], bc = b.children[state.sort];
      const av = ac?.dataset.order || '', bv = bc?.dataset.order || '';
      if (!av && bv) return 1;
      if (av && !bv) return -1;
      const comparison = ac?.dataset.orderKind === 'number' && bc?.dataset.orderKind === 'number'
        ? Number(av) - Number(bv) : av.localeCompare(bv,'en',{numeric:true,sensitivity:'base'});
      return comparison * state.direction || Number(a.dataset.index) - Number(b.dataset.index);
    });
    const body = panel.querySelector('tbody');
    // Append each record together with its details row to keep disclosure aligned.
    matches.forEach(row => body.append(row, row.nextElementSibling));
  }
  const pages = Math.max(1, Math.ceil(matches.length/state.size));
  state.page = Math.max(1,Math.min(pages,state.page));
  const start = (state.page-1)*state.size;
  const visible = new Set(matches.slice(start,start+state.size));
  rows.forEach(row => {
    const show = visible.has(row), button = row.querySelector('[data-row-toggle]');
    const detail = row.nextElementSibling;
    row.hidden = !show;
    if (!show) button.setAttribute('aria-expanded','false');
    detail.hidden = !show || button.getAttribute('aria-expanded') !== 'true';
    if (detail.hidden) detail.firstElementChild.replaceChildren();
  });
  const empty = panel.querySelector('.table-empty');
  empty.hidden = matches.length > 0;
  empty.querySelector('td').textContent = rows.length ? 'No records match these filters.' : 'No records available.';
  panel.querySelector('[data-table-count]').textContent = matches.length
    ? `${num(start+1)}–${num(Math.min(start+state.size,matches.length))} of ${num(matches.length)} records` : '0 records';
  panel.querySelector('.table-pagination').hidden = matches.length <= 10;
  panel.querySelector('[data-page-number]').textContent = `${state.page} / ${pages}`;
  panel.querySelector('[data-page-prev]').disabled = state.page <= 1;
  panel.querySelector('[data-page-next]').disabled = state.page >= pages;
  for(const button of panel.querySelectorAll('[data-health-filter]'))button.setAttribute('aria-pressed',String(button.dataset.healthFilter===(filters[0]||'')));
  const badge = panel.querySelector('[data-filter-badge]');
  if (badge) {
    const count = filters.slice(panel.querySelector('[data-health-filter]')?1:0).filter(Boolean).length;
    badge.hidden = !count;
    badge.textContent = String(count);
  }
}
function moreMenu(workspace, selected='') {
  const element=workspace.querySelector('[data-more-tabs]');
  if(!element)return;
  const items=JSON.parse(element.dataset.moreTabs);
  mountMoreTabs(element,items,selected,value=>{
    const button=[...workspace.querySelectorAll('[data-table-tab]')].find(item=>item.dataset.tableTab===value);
    if(button)selectTab(button);
  });
}
function recordIdentity(row) {
  const data=JSON.parse(row.dataset.record);
  return JSON.stringify(data.id ?? data.source_id ?? data.key ?? data.name ?? data.code ?? data);
}
export function captureViewControls(root) {
  return {
    selected: root.querySelector('[data-table-tab][aria-selected="true"]')?.dataset.tableTab,
    panels: [...root.querySelectorAll('[data-table-panel]')].map(panel=>({
      id:panel.id, state:{...stateFor(panel)},
      search:panel.querySelector('[data-table-search]').value,
      filters:[...panel.querySelectorAll('[data-column-filter]')].map(el=>el.value),
      scroll:panel.querySelector('.table-scroll').scrollTop,
      expanded:[...panel.querySelectorAll('[data-row-toggle][aria-expanded="true"]')].map(button=>recordIdentity(button.closest('[data-table-row]')))
    }))
  };
}
export function mountViewComponents(root, saved, options={}) {
  pruneComponents();
  for(const prior of saved?.panels||[]){
    const panel=[...root.querySelectorAll('[data-table-panel]')].find(el=>el.id===prior.id);
    if(!panel)continue;
    Object.assign(stateFor(panel),prior.state);
    panel.querySelector('[data-table-search]').value=prior.search;
    panel.querySelector('[data-page-size]').value=String(prior.state.size);
    panel.querySelectorAll('[data-column-filter]').forEach((el,i)=>{el.value=prior.filters[i]||'';});
    if(prior.state.sort>=0){
      const button=panel.querySelector(`[data-sort="${prior.state.sort}"]`);
      if(button){button.closest('th').setAttribute('aria-sort',prior.state.direction===1?'ascending':'descending');button.querySelector('svg').outerHTML=icon(prior.state.direction===1?'up':'down');}
    }
    update(panel);
    for(const row of panel.querySelectorAll('[data-table-row]:not([hidden])')){
      if(!prior.expanded.includes(recordIdentity(row)))continue;
      const button=row.querySelector('[data-row-toggle]'), detail=row.nextElementSibling;
      button.setAttribute('aria-expanded','true');
      detail.firstElementChild.innerHTML=details(JSON.parse(row.dataset.record),panel.id==='sources-registry-panel');
      detail.hidden=false;
    }
    panel.querySelector('.table-scroll').scrollTop=prior.scroll;
  }
  root.querySelectorAll('.table-workspace').forEach(workspace=>{
    const wanted=options.records||saved?.selected;
    const tab=[...workspace.querySelectorAll('[data-table-tab]')].find(el=>el.dataset.tableTab===wanted);
    if(tab){selectTab(tab);if(options.records)delete options.records;}
    else moreMenu(workspace,workspace.querySelector('[data-table-tab][aria-selected="true"]')?.dataset.tableTab);
  });
  if(options.health){
    const panel=root.querySelector('#sources-registry-panel');
    if(panel){panel.querySelector('[data-column-filter="0"]').value=options.health;update(panel,true);delete options.health;}
  }
}
function selectTab(tab, focus = false) {
  const workspace = tab.closest('.table-workspace');
  const title = workspace.querySelector('[data-panel-title]');
  if (title) title.textContent = tab.dataset.panelTitleText;
  workspace.querySelectorAll('[data-table-tab]').forEach(button => {
    const selected = button === tab;
    button.setAttribute('aria-selected',String(selected));
    button.tabIndex = selected ? 0 : -1;
    workspace.querySelector('#'+button.getAttribute('aria-controls')).hidden = !selected;
  });
  workspace.querySelectorAll('.filter-menu[open]').forEach(menu => { menu.open = false; });
  moreMenu(workspace,tab.dataset.tableTab);
  if (focus&&!tab.hidden) tab.focus();
}
export function bindViews(root) {
  if (!root || bound.has(root)) return;
  bound.add(root);
  root.addEventListener('input', event => {
    if (event.target.matches('[data-table-search]')) update(event.target.closest('[data-table-panel]'),true);
  });
  root.addEventListener('change', event => {
    const panel = event.target.closest('[data-table-panel]');
    if (!panel) return;
    if (event.target.matches('[data-column-filter]')) update(panel,true);
    if (event.target.matches('[data-page-size]')) {
      stateFor(panel).size = Number(event.target.value);
      update(panel,true);
    }
  });
  root.addEventListener('click', event => {
    const target = event.target;
    const tab = target.closest('[data-table-tab]');
    if (tab) { selectTab(tab); return; }
    const panel = target.closest('[data-table-panel]');
    if (!panel) return;
    const health = target.closest('[data-health-filter]');
    if(health){panel.querySelector('[data-column-filter="0"]').value=health.dataset.healthFilter;update(panel,true);return;}
    const state = stateFor(panel);
    const sort = target.closest('[data-sort]');
    if (sort) {
      const index = Number(sort.dataset.sort);
      state.direction = state.sort === index ? -state.direction : 1;
      state.sort = index;
      panel.querySelectorAll('[data-sort]').forEach(button => {
        const selected = button === sort;
        button.closest('th').setAttribute('aria-sort',selected ? (state.direction === 1 ? 'ascending' : 'descending') : 'none');
        button.querySelector('svg').outerHTML = icon(selected ? (state.direction === 1 ? 'up' : 'down') : 'sort');
      });
      update(panel,true);
      return;
    }
    const toggle = target.closest('[data-row-toggle]');
    if (toggle) {
      const open = toggle.getAttribute('aria-expanded') !== 'true';
      const row = toggle.closest('[data-table-row]');
      const detail = row.nextElementSibling;
      toggle.setAttribute('aria-expanded',String(open));
      if (open) detail.firstElementChild.innerHTML = details(JSON.parse(row.dataset.record),panel.id==='sources-registry-panel');
      else detail.firstElementChild.replaceChildren();
      detail.hidden = !open;
      return;
    }
    const close = target.closest('[data-detail-close]');
    if (close) {
      const detail = close.closest('.detail-row');
      const button = detail.previousElementSibling?.querySelector('[data-row-toggle]');
      if (button) { button.setAttribute('aria-expanded','false'); button.focus(); }
      detail.hidden = true;
      detail.firstElementChild.replaceChildren();
      return;
    }
    if (target.closest('[data-clear-filters]')) {
      panel.querySelectorAll('[data-column-filter]').forEach(select => { select.value = ''; });
      update(panel,true);
    } else if (target.closest('[data-page-prev]')) {
      state.page--; update(panel);
    } else if (target.closest('[data-page-next]')) {
      state.page++; update(panel);
    }
  });
  root.addEventListener('keydown', event => {
    const tab = event.target.closest('[data-table-tab]');
    if (tab && ['ArrowLeft','ArrowRight','Home','End'].includes(event.key)) {
      event.preventDefault();
      const tabs = [...tab.parentElement.querySelectorAll('[data-table-tab]')], i = tabs.indexOf(tab);
      const next = event.key === 'Home' ? 0 : event.key === 'End' ? tabs.length-1
        : (i + (event.key === 'ArrowRight' ? 1 : -1) + tabs.length) % tabs.length;
      selectTab(tabs[next],true);
    }
    if (event.key === 'Escape') {
      const menu = event.target.closest('.filter-menu[open]');
      if (menu) { menu.open = false; menu.querySelector('summary').focus(); }
    }
  });
  root.addEventListener('click', event => {
    root.querySelectorAll('.filter-menu[open]').forEach(menu => {
      if (!menu.contains(event.target)) menu.open = false;
    });
  });
}
