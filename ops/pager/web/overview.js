import { icon, escapeHTML as safe } from './icons.js';
import { badge, panel as card } from './ui.js';
import { issueDestination, issueLabel } from './views.js';

const labels = {reports: 'Reports discovered', clusters: 'Clusters created', approvals: 'Reviews approved', calls: 'Model calls'};
const number = value => typeof value === 'number' && Number.isFinite(value) ? value.toLocaleString('en-US') : '—';
const time = value => value ? new Date(value).toLocaleTimeString([], {hour:'2-digit', minute:'2-digit', hourCycle:'h23',timeZone:'UTC'}) : '—';
const date = value => value ? new Date(value).toLocaleString([], {month:'short', day:'numeric', hour:'2-digit', minute:'2-digit', timeZone:'UTC', timeZoneName:'short'}) : '—';
const title = value => String(value ?? '').replaceAll('_',' ').replace(/^./, c => c.toUpperCase());
const stateTone = value => ['succeeded','published','approved','healthy','ok'].includes(value) ? 'good' : ['failed','error','rejected'].includes(value) ? 'bad' : 'warn';
const link = (destination, label) => `<a href="#${destination}">${safe(label)} ${icon('arrow', 13)}</a>`;
const pill = value => badge(title(value || 'Unknown'),stateTone(value));
let activeMetric = 'reports', period = 6;

function editionSummary(snapshot, analytics) {
  const plan = snapshot.editions?.[0] || analytics.recentPlans?.[0];
  const capacity = plan?.detail?.capacity || plan?.capacity;
  if (!capacity || !plan) return card('<div class="edition-empty"><h2>Edition</h2><p class="empty-state">No current plan available.</p></div>', 'edition-hero');
  const progress = Math.max(0, Math.min(100, 100 * Number(capacity.approvedNew || 0) / Math.max(1, Number(capacity.requested || 0))));
  const remaining=Number.isFinite(capacity.requested)&&Number.isFinite(capacity.approvedNew)?Math.max(0,capacity.requested-capacity.approvedNew):null;
  const missing=plan.detail?.missingSections || plan.missing_sections || [];
  const desks=Array.isArray(capacity.desks)?capacity.desks:[];
  return card(`<div class="edition-heading"><div><h2>Edition readiness</h2><span class="muted">${safe(date(plan.slot))}</span></div>${pill(plan.state)}</div>
    <div class="edition-progress-line"><div class="edition-number">${number(capacity.approvedNew)}<small> / ${number(capacity.requested)}</small></div><span>Fresh approved stories</span></div>
    <div class="track" role="progressbar" aria-label="Fresh approved stories" aria-valuemin="0" aria-valuemax="100" aria-valuenow="${Math.round(progress)}"><span style="width:${progress}%"></span></div>
    <div class="edition-progress-notes"><span><b>${number(remaining)}</b> fresh remaining</span>${capacity.carried?`<span>${number(capacity.carried)} carryovers</span>`:''}${missing.length?`<span class="missing-desks">${safe(missing.length===7?'All desks':missing.length>2?`${missing.length} desks`:missing.map(title).join(', '))} awaiting coverage</span>`:''}</div>
    ${desks.length && missing.length!==7?`<div class="edition-desks" aria-label="Fresh approved by desk">${desks.map(desk=>`<a href="#Editions" class="desk-count" data-empty="${desk.approved===0}"><span>${safe(title(desk.section))}</span><strong>${number(desk.approved)}</strong></a>`).join('')}</div>`:''}
    <div class="edition-actions">${link('Editions','Edition inventory')}${link('Diagnostics','Diagnostics')}</div>`, 'edition-hero');
}

function kpis(snapshot, analytics) {
  const rows = (analytics.timeline || []).slice(-period);
  const fallback = {
    reports: [snapshot.counts?.reports, 'Reports · all time'],
    clusters: [snapshot.counts?.clusters, 'Clusters · all time'],
    approvals: [snapshot.counts?.articles, 'Articles · all time'],
    calls: [snapshot.counts?.modelCallsToday, 'Calls · today UTC']
  };
  return Object.entries(labels).map(([key,label]) => {
    const value = rows.length ? rows.reduce((sum,row)=>sum+(row.counts?.[key]||0),0) : fallback[key][0];
    return `<button class="kpi" data-metric="${key}" aria-pressed="${key===activeMetric}"><span>${safe(rows.length?label:fallback[key][1])}</span><b>${number(value)}</b></button>`;
  }).join('');
}

function sourceHealth(snapshot, analytics) {
  const fallback=snapshot.feeds||{};
  const health=analytics.feedHealth||{registered:fallback.active,healthy:fallback.healthy,failing:fallback.errors,unpolled:Math.max(0,(fallback.active||0)-(fallback.healthy||0)-(fallback.errors||0))};
  const segments=[['Healthy',health.healthy,'var(--good)'],['Failing',health.failing,'var(--bad)'],['Host backoff',health.hostBackoff,'var(--warn)'],['Unpolled',health.unpolled,'var(--line-strong)']].filter(([,value])=>typeof value==='number');
  const total=typeof health.registered==='number'?health.registered:0;
  const healthy=total&&Number.isFinite(health.healthy)?Math.round(1000*health.healthy/total)/10:null;
  return card(`<div class="panelhead"><h2>Sources</h2>${link('Sources','Registry')}</div><div class="health-body"><div class="health-total">${healthy===null?'—':number(healthy)+'%'} <span>healthy</span></div><div class="muted">${number(health.registered)} active feeds</div>
    <div class="health-track" role="img" aria-label="${segments.map(([name,value])=>`${name} ${number(value)}`).join(', ')}">${segments.map(([,value,color])=>`<span style="width:${Math.max(0,value*100/Math.max(total,1))}%;background:${color}"></span>`).join('')}</div>
    <div class="health-rows">${segments.filter(([name,value])=>value>0||name==='Healthy'||name==='Failing').map(([name,value,color])=>`<div class="health-row"><i style="background:${color}"></i>${name}<b>${number(value)}</b></div>`).join('')}</div></div>
    <div class="health-footer"><span>Last poll · UTC</span><span>${safe(time(health.lastSuccess))}</span></div>`, 'health-card');
}

function pipeline(analytics) {
  const stages = Object.values((analytics.stages || []).reduce((result, stage) => {
    const row = result[stage.stage] ??= {name: stage.stage, runs: 0, failures: 0, last:'', status: ''};
    row.runs += Number(stage.runs || 0);
    if (stage.outcome === 'failed') row.failures += Number(stage.runs || 0);
    const last = stage.last_start || stage.last_started_at || '';
    if (last > row.last) { row.last = last; row.status = stage.outcome; }
    return result;
  }, {})).sort((a,b)=> b.last.localeCompare(a.last));
  return `<section class="panel"><div class="panelhead"><h2>Pipeline activity</h2>${link('Pipeline','View runs')}</div>
    <div class="table-scroll"><table class="data-table stage-table"><thead><tr><th>Stage</th><th>Latest status</th><th class="num">Runs</th><th class="num">Failures</th><th>Last run</th></tr></thead><tbody>
    ${stages.map(row=>`<tr><td><a href="#Pipeline">${safe(row.name)}</a></td><td>${pill(row.status)}</td><td class="num">${number(row.runs)}</td><td class="num">${number(row.failures)}</td><td>${safe(time(row.last))}</td></tr>`).join('')}
    </tbody></table>${stages.length ? '' : '<div class="empty-state">Stage activity is available once detailed diagnostics load.</div>'}</div>
    ${analytics.windowHours ? `<div class="panel-footer"><span>${number(analytics.windowHours)}-hour observation window</span></div>` : ''}</section>`;
}

function issues(analytics, loading) {
  const codes=(analytics.issues||[]).map(value=>typeof value==='string'?value:value.code||'Diagnostic flag');
  const priority=code=>/edition_delayed|publication|daily_limit|edition_limit/.test(code)?0:/failure|expired|unhealthy|error|held/.test(code)?1:2;
  codes.sort((a,b)=>priority(a)-priority(b));
  return card(`<div class="panelhead"><h2>Needs attention</h2>${codes.length?badge(String(codes.length),'warn'):''}</div>
    ${codes.length?`<ul class="attention-list">${codes.slice(0,4).map(code=>`<li><a href="#${issueDestination(code).route}"><span class="attention-indicator" data-urgent="${priority(code)===0}"></span><span>${safe(issueLabel(code,analytics.windowHours))}</span>${icon('arrow',13)}</a></li>`).join('')}</ul>`:`<div class="attention-empty">${loading?'Loading diagnostics…':analytics.complete?'No recorded issues.':'Diagnostics unavailable.'}</div>`}
    <div class="attention-footer">${link('Operations?records=issues',codes.length>4?`View all ${codes.length} flags`:'View diagnostics')}</div>`, 'attention-card');
}

export function renderOverview(snapshot, analytics, loading=false) {
  return `<div class="overview-board"><div class="overview-main">${editionSummary(snapshot,analytics)}${card('<div id="chart-panel"></div>','throughput-card')}</div><aside class="overview-side">${issues(analytics,loading)}${sourceHealth(snapshot,analytics)}</aside></div>
    <details class="overview-disclosure"><summary><span>${icon('Pipeline',16)} Recent stage activity</span><span>${icon('chevron',14)}</span></summary>${pipeline(analytics)}</details>`;
}

function queueChart(snapshot, loading) {
  const items = Object.entries(snapshot.jobs || {});
  const max = Math.max(1,...items.map(([,value])=>Number(value)||0));
  return `<div class="panelhead"><h2>Job queue</h2>${link('Pipeline?records=jobs','View queue')}</div><div class="queue-chart">${items.map(([state,count])=>`<div class="queue-row"><span>${safe(title(state))}</span><div class="queue-track"><div style="width:${100 * Number(count || 0) / max}%;background:${state === 'held' ? 'var(--chart-4)' : state === 'succeeded' ? 'var(--chart-3)' : 'var(--chart)'}"></div></div><b>${number(count)}</b></div>`).join('') || '<div class="empty-state">No queue data.</div>'}</div><div class="panel-footer">${loading ? 'Loading hourly history…' : 'Hourly history unavailable. Refresh to retry.'}</div>`;
}

export function bindOverview(root, snapshot, analytics, loading = false) {
  const panel = root.querySelector('#chart-panel');
  if (!panel) return;
  const drawChart = () => {
    const timeline = analytics.timeline || [];
    if (!timeline.length) { panel.innerHTML = queueChart(snapshot, loading); return; }
    const maxWindow = Number(analytics.windowHours) || 6;
    const options = [3,6,12,24].filter(value => value <= maxWindow);
    if (!options.includes(period)) period = options.at(-1) || maxWindow;
    const rows = timeline.slice(-period);
    const values = rows.map(row => row.counts?.[activeMetric] || 0);
    const max = Math.max(4, Math.ceil(Math.max(...values) / 4) * 4);
    const width = 640, height = 180;
    const points = values.map((value,i)=>[width * i / Math.max(1,values.length - 1), height * (1 - value/max)]);
    const path = points.map(([x,y],i)=>`${i ? 'L' : 'M'}${x},${y}`).join(' ');
    panel.innerHTML = `<div class="panelhead"><h2>Throughput</h2><div class="chart-selector"><select aria-label="Time window" data-chart-period>${options.map(value=>`<option value="${value}" ${value===period?'selected':''}>Last ${value}h</option>`).join('')}</select></div></div>
      <div class="kpis" role="group" aria-label="Throughput metric">${kpis(snapshot,analytics)}</div>
      <div class="plot">${[4,3,2,1,0].map(i=>`<div class="gridline" style="top:${(4-i)*25}%"><span>${number(max*i/4)}</span></div>`).join('')}
      <svg viewBox="0 0 ${width} ${height}" preserveAspectRatio="none" role="img" aria-label="${safe(labels[activeMetric])}, hourly"><path d="${path} L${width},${height} L0,${height} Z" fill="var(--chart)" opacity=".09"/><path d="${path}" stroke="var(--chart)" stroke-width="1.8" stroke-linejoin="round" fill="none" vector-effect="non-scaling-stroke"/></svg>
      <div class="axis">${rows.map((row,index)=>index % Math.ceil(rows.length/6) === 0 ? `<span style="left:${100*index / Math.max(1,rows.length-1)}%">${safe(time(row.bucket))}</span>` : '').join('')}</div><output hidden></output></div><div class="panel-footer"><span>Hourly observations</span><span>UTC</span></div>`;
    panel.querySelector('[data-chart-period]').onchange = event => { period = Number(event.target.value); drawChart(); };
    for(const button of panel.querySelectorAll('.kpi'))button.onclick=()=>{activeMetric=button.dataset.metric;drawChart();};
    const plot = panel.querySelector('.plot'), tooltip = panel.querySelector('output');
    plot.onpointermove = event => {
      const fraction = Math.min(1,Math.max(0,(event.clientX - plot.getBoundingClientRect().left) / plot.clientWidth));
      const i = Math.round(fraction * (rows.length-1));
      tooltip.hidden = false; tooltip.style.left = `${Math.min(68, fraction*100)}%`;
      tooltip.textContent = `${time(rows[i].bucket)} · ${number(values[i])}`;
    };
    plot.onpointerleave = () => { tooltip.hidden = true; };
  };
  drawChart();
}
