import {icon} from './icons.js'
import {renderView, bindViews} from './views.js'

const $ = s => document.querySelector(s)
const root = $('#content')
const pages = ['Overview','Pipeline','Sources','Editions','Models','Operations']
const data = {}
const esc = s => String(s ?? '').replace(/[&<>"']/g,c=>({'&':'&amp;','<':'&lt;','>':'&gt;','"':'&quot;',"'":'&#39;'}[c]))
const fmt = n => Number.isFinite(n) ? n.toLocaleString('en-US') : '—'
const hour = d => new Date(d).toLocaleTimeString('en-GB',{hour:'2-digit',minute:'2-digit'})
let page, period = 6, metric = 'reports'
const labels = {reports:'Reports',clusters:'Clusters',polls:'Feed polls',approvals:'Approvals',calls:'Model calls'}
$('nav').innerHTML = pages.map((p,i)=> (i===1?'<small>Newsroom</small>':i===4?'<small>Infrastructure</small>':'')+
  '<a href="#'+p+'">'+icon(p)+p+'</a>').join('')
for(const id of ['menu','search','help','refresh']) $('#'+id).insertAdjacentHTML('afterbegin',icon(id))
$('#menu').onclick=()=>document.body.classList.toggle('fold')
const dialog=$('dialog')
function modal(html){
 $('#modal').innerHTML=html
 dialog.showModal()
}
$('#help').onclick=()=>modal('<h2>Workspace shortcuts</h2><p>⌘ K or Ctrl K　 Find a page</p><p>R　 Refresh the current view</p><p>Esc　 Close this panel</p><hr><p>Read-only session over SSH. Open red-letter-pager in Terminal for changes.</p>')
$('#search').onclick=()=>{
 modal('<input id="query" aria-label="Find a page" placeholder="Find a page…"><div id="results"></div>')
 const input=$('#query')
 input.oninput=()=>{
  const matches=pages.filter(p=>p.toLowerCase().includes(input.value.trim().toLowerCase()))
  $('#results').innerHTML=matches.map(p=>'<a href="#'+p+'">'+icon(p)+p+'</a>').join('') || '<p>No matching pages</p>'
 }
 input.oninput()
 input.focus()
 input.onkeydown=e=>{if(e.key==='Enter') $('#results a')?.click()}
}
dialog.onclick=e=>{if(e.target===dialog||e.target.closest('a'))dialog.close()}
window.onkeydown=e=>{
 if((e.metaKey||e.ctrlKey)&&e.key.toLowerCase()==='k'){e.preventDefault();if(!dialog.open)$('#search').click()}
 else if(!dialog.open && !e.metaKey && !e.ctrlKey && e.key==='r' && !e.target.matches('input,select'))refresh()
}
function trend(values, color, id, width, height, max, area=true){
 if(!values.length)return ''
 const points=values.map((v,i)=>[width*i/Math.max(1,values.length-1),height*(1-v/max)])
 const line=points.map(([x,y],i)=>i?'L'+x+','+y:'M'+x+','+y).join(' ')
 return `<defs><linearGradient id="${id}" x2="0" y2="1"><stop stop-color="${color}" stop-opacity=".18"/><stop offset="1" stop-color="${color}" stop-opacity=".015"/></linearGradient></defs>
 ${area?'<path d="'+line+' L'+width+' '+height+' L0 '+height+'Z" fill="url(#'+id+')"/>':''}
 <path class="trace" d="${line}" stroke="${color}" stroke-width="2" vector-effect="non-scaling-stroke" fill="none" stroke-linejoin="round"/>`
}
const colors=['#4361d8','#008d90','#8755c7','#de692e']
function overview(a, snapshot){
 const timeline=a.timeline||[]
 const plan=snapshot.editions?.[0]||a.recentPlans?.[0], capacity=plan?.capacity||plan?.detail?.capacity
 const progress=capacity?`<a class="progress" href="#Editions"><span>${plan.state==='published'?'Published edition':'Latest edition plan'}</span><b>${fmt(capacity.approvedNew)} / ${fmt(capacity.requested)} fresh stories</b><progress value="${Number(capacity.approvedNew)||0}" max="${Number(capacity.requested)||100}"></progress>${icon('arrow')}</a>`:''
 const health=a.feedHealth||{registered:snapshot.feeds?.active,healthy:snapshot.feeds?.healthy,failing:snapshot.feeds?.errors,unpolled:Math.max(0,(snapshot.feeds?.active||0)-(snapshot.feeds?.healthy||0)-(snapshot.feeds?.errors||0))}
 const metrics=['reports','clusters','approvals','calls']
 const totals=snapshot.counts||{}
 const fallback={reports:[totals.reports,'Reports · all time'],clusters:[totals.clusters,'Clusters · all time'],approvals:[totals.articles,'Articles · all time'],calls:[totals.modelCallsToday,'Model calls · today UTC']}
 const cards=metrics.map((k,i)=>{
  const vals=timeline.map(t=>t.counts[k]||0)
  return `<button class="kpi" data-metric="${k}" aria-pressed="${metric===k}"><span>${vals.length?labels[k]:fallback[k][1]}</span><b>${vals.length?fmt(vals.reduce((v,n)=>v+n,0)):fmt(fallback[k][0])}</b>
  <svg viewBox="0 0 100 40" preserveAspectRatio="none" aria-hidden="true">${trend(vals,colors[i],'spark'+i,100,40,Math.max(1,...vals))}</svg></button>`
 }).join('')
 const segments=[['Healthy',health.healthy,'#158779'],['Failing',health.failing,'#e65842'],['Host backoff',health.hostBackoff,'#e3a137'],['Unpolled',health.unpolled,'#c5ced8']]
 let angle=0
 const ring=segments.map(([_,n,c])=>{const start=angle;angle+=360*(n||0)/(health.registered||1);return c+' '+start+'deg '+angle+'deg'}).join(',')
 const stages=Object.values((a.stages||[]).reduce((acc,s)=>{
 const row=acc[s.stage]??={name:s.stage,total:0,failed:0,last:'',status:''}
 row.total+=s.runs
 if(s.outcome==='failed')row.failed+=s.runs
 const last=s.last_start||s.last_started_at||''
 if(last>row.last){row.last=last;row.status=s.outcome}
 return acc
 },{})).sort((a,b)=>b.last.localeCompare(a.last))
 return `${progress}<div class="eyebrow">${timeline.length?'Last '+fmt(a.windowHours)+' hours':'Live totals'}</div><div class="kpis">${cards}</div>
 <div class="split"><section class="panel" id="chart"></section>
 <section class="panel"><div class="panelhead"><h2>Source health</h2><a href="#Sources" aria-label="View sources">${icon('arrow')}</a></div>
 <div class="donutwrap"><div class="donut" style="background:conic-gradient(${ring})"><div><strong>${fmt(health.registered)}</strong><small>Feeds</small></div></div>
 <div class="legend">${segments.map(([name,n,c])=>`<div><i style="background:${c}"></i>${name}<b>${fmt(n)}</b></div>`).join('')}</div></div>
 <div class="foot">Last successful poll <b>${health.lastSuccess?hour(health.lastSuccess):'—'}</b></div></section></div>
 <section class="panel table"><div class="panelhead"><h2>Pipeline activity</h2><a href="#Pipeline">View pipeline ${icon('arrow')}</a></div>
 <div class="overflow"><table><thead><tr><th>Stage</th><th>Latest status</th><th>Runs</th><th>Failures</th><th>Last started</th></tr></thead><tbody>
 ${stages.map(s=>`<tr><td><a href="#Pipeline">${icon('Pipeline')}${esc(s.name)}</a></td><td><span class="status-pill" data-tone="${s.status==='succeeded'?'good':s.status==='failed'?'bad':'warn'}">${esc(s.status)}</span></td><td>${fmt(s.total)}</td><td>${fmt(s.failed)}</td><td>${s.last?hour(s.last):'—'}</td></tr>`).join('')}
 </tbody></table></div>${stages.length?'':`<p>${Object.entries(snapshot.jobs||{}).map(([k,v])=>esc(k)+' '+fmt(v)).join(' · ')||'No stage activity available.'}</p>`}</section>`
}
function chart(){
 const timeline=data.analytics?.timeline||[]
 const windowHours=data.analytics?.windowHours||6
 const windows=[3,6,12,24].filter(n=>n<=windowHours)
 if(!windows.includes(period))period=windows[windows.length-1]||windowHours
 const rows=timeline.slice(-period)
 if(!rows.length){
  const queue=Object.entries(data.overview?.jobs||{})
  const max=Math.max(1,...queue.map(([,n])=>n))
  $('#chart').innerHTML=`<div class="panelhead"><h2>Newsroom job queue</h2></div>
  <div class="queue-chart">${queue.map(([state,count])=>`<div class="queue-row"><span>${esc(state)}</span><div class="queue-track"><div style="width:${100*count/max}%;background:${state==='held'?'#e3a137':state==='succeeded'?'#158779':'#4361d8'}"></div></div><b>${fmt(count)}</b></div>`).join('')||'<p>No queue data available.</p>'}</div>
  <div class="foot">${analyticsLoading?'Loading hourly history…':'Hourly history unavailable. Refresh to retry.'}</div>`
  return
 }
 const other=metric==='reports'?'clusters':'reports'
 const values=k=>rows.map(r=>r.counts[k]||0)
 const max=Math.max(4,Math.ceil(Math.max(...values(metric),...values(other))/4)*4)
 const color=colors[['reports','clusters','approvals','calls'].indexOf(metric)]
 const secondary=metric==='reports'?colors[1]:colors[0]
 $('#chart').innerHTML=`<div class="panelhead"><h2>Newsroom throughput</h2><select aria-label="Chart window">${windows.map(n=>'<option value="'+n+'" '+(n===period?'selected':'')+'>Last '+n+' hours</option>').join('')}</select></div>
 <div class="key"><i style="background:${color}"></i>${labels[metric]}<i style="background:${secondary}"></i>${labels[other]}</div>
 <div class="plot">${[4,3,2,1,0].map(n=>'<div class="gridline" style="top:'+(4-n)*25+'%"><span>'+fmt(max*n/4)+'</span></div>').join('')}
 <svg viewBox="0 0 600 180" preserveAspectRatio="none" role="img" aria-label="Hourly ${labels[metric]} and ${labels[other]}">${trend(values(metric),color,'primary',600,180,max)}${trend(values(other),secondary,'secondary',600,180,max,false)}</svg>
 <div class="axis">${rows.map((r,i)=>i%Math.ceil(rows.length/6)===0?'<span style="left:'+100*i/Math.max(rows.length-1,1)+'%">'+hour(r.bucket)+'</span>':'').join('')}</div>
 <output hidden></output></div>`
 $('#chart select').onchange=e=>{period=Number(e.target.value);chart()}
 const plot=$('.plot'),tip=$('output')
 plot.onpointermove=e=>{
  if(!rows.length)return
  const f=Math.min(1,Math.max(0,(e.clientX-plot.getBoundingClientRect().left)/plot.clientWidth))
  const i=Math.round(f*(rows.length-1))
  tip.hidden=false
  tip.style.left=Math.min(68,f*100)+'%'
  tip.textContent=hour(rows[i].bucket)+' · '+labels[metric]+' '+fmt(values(metric)[i])+' · '+labels[other]+' '+fmt(values(other)[i])
 }
 plot.onpointerleave=()=>tip.hidden=true
}
function draw(){
 if(!loaded.has(page))return
 const analytics=data.analytics?.complete?{...data.compact,...data.analytics}:{...data.analytics,...data.compact}
 const display={...data,analytics}
 root.innerHTML=page==='Overview'?overview(display.analytics,data.overview):renderView(page,display)
 if(page==='Overview')chart()
 document.body.classList.add('connected')
 $('#sync').textContent='Snapshot · '+hour(updated.get(page))
}
root.onclick=e=>{
 const card=e.target.closest('[data-metric]')
 if(card){metric=card.dataset.metric;root.querySelectorAll('.kpi').forEach(b=>b.setAttribute('aria-pressed',b===card));chart()}
}
bindViews(root)
async function fetchView(name){
 const response=await fetch('/api/views/'+name,{cache:'no-store'})
 if(!response.ok)throw Error('Could not load '+name+'. Check your SSH connection with red-letter-pager doctor.')
 return (await response.json()).data
}
const loaded=new Set(), updated=new Map()
let generation=0, analyticsLoading=false, analyticsAttempted=false, analyticsCheckedAt=0
async function enrich(force=false){
 if(analyticsLoading||(!force&&Date.now()-analyticsCheckedAt<90000))return
 analyticsLoading=true
 analyticsAttempted=true
 analyticsCheckedAt=Date.now()
 if(page==='Overview'&&loaded.has(page))chart()
 try{
  const full=await fetchView('analytics')
  if(full&&typeof full==='object')data.analytics=full
 }catch(e){
  if(['Overview','Operations','Pipeline','Models'].includes(page))$('#notice').textContent='Detailed diagnostics unavailable. Live summary data remains available.'
 }finally{
  analyticsLoading=false
  if(page==='Overview'&&loaded.has(page))draw()
  if(['Operations','Pipeline','Models'].includes(page)&&loaded.has(page)&&!root.querySelector('details[open]')&&!root.querySelector('input')?.value&&!root.querySelector('select')?.value)draw()
  if(data.analytics?.complete===false&&['Overview','Operations','Pipeline','Models'].includes(page))$('#notice').textContent='Diagnostics returned a partial report. Available metrics are shown.'
 }
}
async function refresh(force=true){
 const token=++generation, selected=page
 $('#refresh').disabled=true
 $('#refresh').lastChild.textContent=' Refreshing…'
 $('#notice').textContent=''
 if(!root.childElementCount)root.innerHTML='<div class="loading">Loading workspace…</div>'
 try{
  const result=await fetchView(selected.toLowerCase())
  if(token!==generation)return
  switch(selected){
   case 'Overview': data.overview=result; break
   case 'Sources': data.feeds=result; break
   case 'Editions': data.edition=result; break
   case 'Operations': data.server=result.host; data.operations=result.operations; break
   default: data.compact=result; break
  }
  loaded.add(selected)
  updated.set(selected,new Date())
  draw()
  if(['Overview','Operations','Models','Pipeline'].includes(selected))enrich(force)
 }catch(e){
  if(token!==generation)return
  $('.loading')?.remove()
  $('#notice').textContent=e.message
  document.body.classList.remove('connected')
  $('#sync').textContent='Refresh failed'
 }finally{if(token===generation){$('#refresh').disabled=false;$('#refresh').lastChild.textContent=' Refresh'}}
}
function route(){
 const previous=page
 page=pages.find(p=>p===location.hash.slice(1))||pages[0]
 if(previous!==page){generation++;$('#refresh').disabled=false;$('#refresh').lastChild.textContent=' Refresh';$('#notice').textContent=''}
 $('h1').textContent=page
 document.title=page+' · Red Letter Pager'
 document.querySelectorAll('nav a').forEach(a=>a.setAttribute('aria-current',a.textContent===page?'page':'false'))
 if(matchMedia('(max-width:940px)').matches)document.body.classList.remove('fold')
 root.replaceChildren()
 draw()
 if(!loaded.has(page))refresh(false)
 else if(!analyticsAttempted&&(page==='Overview'||page==='Operations'))enrich()
 window.scrollTo(0,0)
}
window.onhashchange=route
$('#refresh').onclick=refresh
route()
