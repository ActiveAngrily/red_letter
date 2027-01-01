// Read-only Pager views. All server-provided values are escaped before entering markup.
const escapeHTML = value => String(value ?? '').replace(/[&<>"']/g, c => ({
  '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;', "'": '&#39;'
})[c]);
const array = value => Array.isArray(value) ? value : [];
const object = value => value && typeof value === 'object' && !Array.isArray(value) ? value : {};
const label = value => String(value ?? '').replace(/([a-z])([A-Z])/g, '$1 $2').replace(/[_-]+/g, ' ').replace(/^./, c => c.toUpperCase());
const number = value => typeof value === 'number' && Number.isFinite(value) ? value.toLocaleString() : String(value ?? 'Unavailable');
const display = value => {
  if (value == null || value === '') return 'Unavailable';
  if (typeof value === 'boolean') return value ? 'Yes' : 'No';
  if (typeof value === 'number') return number(value);
  if (Array.isArray(value)) return value.length ? value.map(display).join(', ') : 'None';
  if (typeof value === 'object') return JSON.stringify(value, null, 2);
  return String(value);
};
const tone = value => {
  const s = String(value ?? '').toLowerCase();
  if (['ok', 'healthy', 'succeeded', 'success', 'published', 'complete', 'active', 'configured', 'running', 'approved', 'accepted', 'true'].includes(s)) return 'good';
  if (['error', 'failed', 'failure', 'unhealthy', 'rejected', 'oom', 'false', 'blocked'].includes(s)) return 'bad';
  if (['held', 'deferred', 'pending', 'paused', 'shadow', 'backoff', 'expired', 'warning', 'unconfigured', 'unset', 'disabled', 'unpolled'].includes(s)) return 'warn';
  return 'neutral';
};
const pill = (value, t = tone(value)) => `<span class="status-pill" data-tone="${escapeHTML(t)}">${escapeHTML(label(value || 'Unknown'))}</span>`;
const field = (key, value) => `<div class="detail-field"><span class="detail-label">${escapeHTML(label(key))}</span><span class="detail-value">${escapeHTML(display(value))}</span></div>`;
const fields = value => `<div class="detail-grid">${Object.entries(object(value)).map(([k,v]) => field(k,v)).join('')}</div>`;
const metric = (title, value) => `<div class="metric-card"><span class="metric-label">${escapeHTML(title)}</span><strong class="metric-value">${escapeHTML(display(value))}</strong></div>`;
const metrics = entries => entries.length ? `<div class="metric-grid">${entries.map(([k,v]) => metric(k,v)).join('')}</div>` : '';
const item = (title, meta, state, detail, category = '') => {
  const search = [title, meta, state, category, JSON.stringify(detail)].join(' ').toLowerCase();
  return `<details class="view-item" data-view-item data-category="${escapeHTML(Array.isArray(category) ? category.join('|') : category)}" data-search="${escapeHTML(search)}"><summary class="view-item-heading"><span class="view-item-title">${escapeHTML(title)}</span><span class="view-item-meta">${escapeHTML(meta)}</span>${state ? pill(state) : ''}</summary>${fields(detail)}</details>`;
};
const section = (title, items) => `<section class="view-section"><h3>${escapeHTML(title)}</h3>${items.length ? `<div class="view-list">${items.join('')}</div>` : '<p class="view-empty">No records available.</p>'}</section>`;
const rows = (list, title, meta, state, category) => array(list).map(r => {
  const row = object(r);
  return item(typeof title === 'function' ? title(row) : row[title] ?? label(category),
    typeof meta === 'function' ? meta(row) : meta ? display(row[meta]) : '',
    typeof state === 'function' ? state(row) : state ? row[state] : '', row, category);
});
const tools = categories => `<div class="view-tools"><label>Search <input class="view-search" type="search" data-view-search placeholder="Search this view"></label><label>Show <select class="view-filter" data-view-filter><option value="">All records</option>${categories.map(c => `<option value="${escapeHTML(c)}">${escapeHTML(c)}</option>`).join('')}</select></label><span class="view-count" data-view-count aria-live="polite"></span></div>`;
const heading = (title, description) => `<p class="view-description">${escapeHTML(description)}</p>`;
const health = f => f.enabled === false ? 'Disabled' : object(f.health).state || 'Unpolled';
const evidence = f => f.body_retrieval_allowed && f.body_model_allowed && f.article_evidence_allowed ? 'Full evidence' : f.feed_brief_allowed ? 'Brief only' : 'Discovery only';

function sources(data) {
  const feeds = array(data.feeds);
  const enabled = feeds.filter(f => f.enabled !== false);
  const list = feeds.map(f => {
    const state = health(f);
    const detail = {...f, evidence_access: evidence(f)};
    return item(f.publisher || f.id || 'Unnamed source', [f.section, f.id, evidence(f)].filter(Boolean).join(' · '), state, detail, ['Sources', f.enabled === false ? 'Disabled' : 'Enabled', state === 'ok' ? 'Healthy' : state === 'error' ? 'Errors' : state, evidence(f)]);
  });
  return heading('Sources', 'Publisher feeds, retrieval permissions and polling health.') +
    metrics([['Registered', feeds.length], ['Enabled', enabled.length], ['Healthy', enabled.filter(f => health(f) === 'ok').length], ['Errors', enabled.filter(f => health(f) === 'error').length]]) +
    tools(['Enabled', 'Disabled', 'Healthy', 'Errors', 'Unpolled', 'Full evidence', 'Brief only', 'Discovery only']) + section('Source registry', list);
}
function editions(data) {
  const edition = object(data.edition), analytics = object(data.analytics), plans = array(edition.plans || analytics.recentPlans), inventory = array(edition.inventory || analytics.inventory), publications = array(analytics.recentPublications);
  const latest = plans[0], capacity = latest?.detail?.capacity || latest?.capacity;
  return heading('Editions', 'Recent edition plans and their current story inventory.') +
    (capacity ? metrics([['Fresh approved', capacity.approvedNew], ['Target', capacity.requested], ['Shortfall', capacity.shortfall], ['Carryovers', capacity.carried]]) : '') +
    metrics([['Recent plans', plans.length], ['Inventory groups', inventory.length], ['Stories in inventory', inventory.reduce((n,r) => n + (Number(r.stories) || 0), 0)]]) +
    tools(['Plans', 'Inventory', 'Publications']) +
    section('Edition plans', rows(plans, 'slot', r => {const c = r.detail?.capacity || r.capacity; return c ? `${number(c.approvedNew)} of ${number(c.requested)} fresh stories` : r.id || '';}, 'state', 'Plans')) +
    section('Story inventory', rows(inventory, r => r.edition_slot || r.status || 'Story inventory', r => `${number(r.stories)} stories`, 'status', 'Inventory')) +
    section('Recent publications', rows(publications, 'scheduled_at', 'published_at', '', 'Publications'));
}
function pipeline(data) {
  const a = object(data.analytics), stages = array(a.stages), jobs = array(a.jobs || a.jobAttempts), problems = array(a.recentStageProblems), feeds = array(a.feedOutcomes || a.feeds);
  return heading('Pipeline', `Stage activity and work queues${a.windowHours ? ` over the last ${a.windowHours} hours` : ''}.`) +
    metrics([['Stage groups', stages.length], ['Open over one hour', a.runsOpenOverOneHour ?? object(a.leases).stale_runs ?? null], ['Recent stage problems', problems.length]]) +
    tools(['Stages', 'Feed polls', 'Jobs', 'Problems', 'Evidence holds', 'Page retrieval']) +
    section('Stage activity', rows(stages, 'stage', r => `${number(r.runs)} runs`, 'outcome', 'Stages')) +
    section('Feed polling', rows(feeds, 'outcome', r => `${number(r.attempts)} attempts`, 'outcome', 'Feed polls')) +
    section('Job queues', rows(jobs, r => r.kind || r.outcome || 'Job attempts', r => `${number(r.jobs ?? r.attempts)} jobs`, r => r.state || r.outcome, 'Jobs')) +
    section('Recent stage problems', rows(problems, 'stage', 'started_at', 'outcome', 'Problems')) +
    section('Evidence holds', rows(a.evidenceHolds, 'edition_slot', r => `${number(r.held)} held`, 'state', 'Evidence holds')) +
    section('Page retrieval', rows(a.publisherPages, 'source_id', r => `${number(r.reports)} reports`, 'outcome', 'Page retrieval'));
}
function models(data) {
  const a = object(data.analytics), calls = array(a.models), quotas = array(a.quotas), deferrals = array(a.modelDeferrals);
  return heading('Models', `Model usage, quotas and provider deferrals${a.windowHours ? ` over the last ${a.windowHours} hours` : ''}.`) +
    metrics([['Calls in window', calls.reduce((n,r) => n + (Number(r.calls) || 0), 0)], ['Model groups', calls.length], ['Deferral groups', deferrals.length]]) +
    tools(['Usage', 'Quotas', 'Deferrals']) +
    section('Model usage', rows(calls, r => [r.role, r.model].filter(Boolean).join(' · ') || 'Model', r => `${number(r.calls)} calls`, 'lifecycle', 'Usage')) +
    section('Provider quotas', rows(quotas, 'model', '', '', 'Quotas')) +
    section('Deferrals', rows(deferrals, r => [r.role, r.model].filter(Boolean).join(' · ') || 'Model', 'reason_code', '', 'Deferrals'));
}
function operations(data) {
  const a = object(data.analytics), server = object(data.server || a.server), issues = array(a.issues), services = object(server.services);
  const serviceRows = Object.entries(services).map(([k,v]) => item(label(k), display(v), '', {result:v}, 'Services'));
  const hostRows = Object.entries(server).filter(([k]) => !['services','releaseEvents'].includes(k)).map(([k,v]) => item(label(k), typeof v === 'object' ? '' : display(v), '', typeof v === 'object' && v !== null && !Array.isArray(v) ? v : {value:v}, 'Host'));
  const issueRows = issues.map(i => item(label(typeof i === 'string' ? i : i.code || 'Issue'), '', 'Warning', typeof i === 'object' ? i : {code:i}, 'Issues'));
  const releases = array(server.releaseEvents), database = object(a.database);
  const dbRows = Object.entries(database).map(([k,v]) => item(label(k), display(v), '', {value:v}, 'Database'));
  const tables = array(a.largestOperationalTables);
  return heading('Operations', 'Host health, release activity and diagnostic issues.') +
    metrics([['Diagnostic issues', a.complete ? issues.length : null], ['Ingress status', server.ingressStatus ?? null], ['Backup age (seconds)', object(server.backup).latestAgeSeconds ?? null]]) +
    tools(['Issues', 'Host', 'Services', 'Database', 'Tables', 'Releases', 'Operations']) +
    section('Diagnostic issues', issueRows) + section('Host status', hostRows) + section('Services', serviceRows) +
    section('Database health', dbRows) + section('Operational tables', rows(tables, 'name', r => `${number(r.bytes)} bytes`, '', 'Tables')) +
    section('Release events', rows(releases, 'event', 'time', 'event', 'Releases')) +
    section('Recent operations', rows(data.operations?.rows, r => r.kind || r.action || r.id, 'requested_at', 'state', 'Operations'));
}

const renderers = {Sources:sources, Editions:editions, Pipeline:pipeline, Models:models, Operations:operations};
export function renderView(view, data = {}) {
  const render = renderers[view];
  if (!render) return '';
  const markup = render(object(data));
  const count = (markup.match(/data-view-item /g) || []).length;
  return `<div class="secondary-view">${markup.replace('aria-live="polite"></span>', `aria-live="polite">${count} of ${count} records</span>`)}</div>`;
}

// Install once on the stable dashboard container. Events also work after a view is replaced.
const bound = new WeakSet();
export function bindViews(root) {
  if (!root || bound.has(root)) return;
  bound.add(root);
  const update = container => {
    const query = (container.querySelector('[data-view-search]')?.value || '').trim().toLowerCase();
    const category = container.querySelector('[data-view-filter]')?.value || '';
    let shown = 0, total = 0;
    container.querySelectorAll('[data-view-item]').forEach(row => {
      total++;
      const visible = (!query || (row.dataset.search || '').includes(query)) && (!category || (row.dataset.category || '').split('|').includes(category));
      row.hidden = !visible;
      if (visible) shown++;
    });
    container.querySelectorAll('.view-section').forEach(section => {
      const items = [...section.querySelectorAll('[data-view-item]')];
      section.hidden = items.length > 0 && items.every(row => row.hidden);
    });
    const count = container.querySelector('[data-view-count]');
    if (count) count.textContent = `${shown} of ${total} records`;
  };
  const handle = event => {
    if (!event.target.matches('[data-view-search], [data-view-filter]')) return;
    const container = event.target.closest('.secondary-view');
    if (container) update(container);
  };
  root.addEventListener('input', handle);
  root.addEventListener('change', handle);
}
