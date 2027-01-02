// Edition diagnostics and local Codex chat. All model text is rendered as text.
import { escapeHTML } from './icons.js'
const state = {
  report: null, slot: null, loading: false, error: '', request: 0
}
const deskNames = ['world','india','politics','business','tech','sports','culture']
const human = value => String(value ?? '').replaceAll('_',' ').replace(/^./, c => c.toUpperCase())
const count = value => Number.isFinite(value) ? value.toLocaleString() : 'Unavailable'
const date = value => {
  const d = new Date(value)
  return Number.isNaN(d.valueOf()) ? String(value ?? '') : d.toLocaleString(undefined, {
    year:'numeric', month:'short', day:'numeric', hour:'2-digit', minute:'2-digit', timeZone:'UTC', hourCycle:'h23', timeZoneName:'short'
  })
}
const qs = selector => document.querySelector(selector)
const current = () => qs('[data-diagnostic-workspace]')
const selectedSlot = () => state.report?.edition?.slot || null
const statusPill = (text, tone='neutral') => `<span class="status-pill" data-tone="${tone}">${escapeHTML(human(text))}</span>`

export function renderDiagnostics() {
  return `<div class="diagnostic-workspace" data-diagnostic-workspace>
    <div class="diagnostic-toolbar">
      <label class="diagnostic-select">Edition <select data-diagnostic-slot aria-label="Select edition"><option>Loading editions…</option></select></label>
    </div>
    <div data-diagnostic-error role="alert" class="diagnostic-error" hidden></div>
    <div data-diagnostic-report><div class="panel empty-state">Loading edition diagnostics…</div></div>
  </div>`
}

function renderReport(root) {
  const report = state.report
  const slot = root.querySelector('[data-diagnostic-slot]')
  const reportNode = root.querySelector('[data-diagnostic-report]')
  if (!report) {
    slot.innerHTML = '<option>Unavailable</option>'
    slot.disabled = true
    reportNode.innerHTML = state.loading ? '<div class="panel loading" role="status">Loading edition diagnostics…</div>' : '<div class="panel empty-state">No edition report is available.</div>'
    return
  }
  const choices = report.availablePlans || []
  const selected = state.loading && state.slot ? state.slot : selectedSlot()
  // An explicitly selected historic edition can be outside the recent list.
  const options = choices.some(p => p.slot === selected) || !selected
    ? choices : [{slot:selected, state:report.edition?.state}, ...choices]
  slot.innerHTML = options.length ? options.map(p =>
    `<option value="${escapeHTML(p.slot)}" ${p.slot === selected ? 'selected' : ''}>${escapeHTML(date(p.slot))} · ${escapeHTML(human(p.state))}</option>`
  ).join('') : '<option>No edition plans</option>'
  slot.disabled = state.loading || !options.length
  if(state.loading && state.slot && state.slot !== selectedSlot()){
    reportNode.innerHTML='<div class="panel loading" role="status">Loading selected edition and article-quality measurements…</div>';
    return
  }
  const edition = report.edition
  if (!edition) {
    reportNode.innerHTML = '<div class="panel empty-state">No edition plans are available for analysis.</div>'
    return
  }
  const m = report.metrics || {}
  const metrics = [
    ['Fresh approvals', Number.isFinite(m.requested) ? `${count(m.approvedNew)} / ${count(m.requested)}` : m.approvedNew],
    ['Commissioned', m.commissioned], ['Held assignments', m.heldStories]
  ]
  if (Number.isFinite(m.distinctApproved) && m.distinctApproved !== m.approvedNew) metrics.push(['Distinct approvals',m.distinctApproved])
  const flags = report.flags || []
  const desks = edition.desks || {}
  const inventory = edition.inventory
  const warnings = flags.filter(f => f.level === 'warning')
  const otherFlags = flags.filter(f => f.level !== 'warning')
  const flagRows = rows => rows.map(f => `<li class="diagnostic-flag">
    <span class="flag-dot" data-level="${escapeHTML(f.level)}" role="img" aria-label="${f.level === 'warning' ? 'Review' : f.level === 'good' ? 'Recorded' : 'Unavailable'}"></span>
    <div><strong>${escapeHTML(f.title)}</strong><p>${escapeHTML(f.detail)}</p></div>
  </li>`).join('')
  const flagHTML = warnings.length ? flagRows(warnings) : '<li class="empty-state">No review flags in the available data.</li>'
  const deskHTML = deskNames.map(d => `<div class="diagnostic-desk"><span>${escapeHTML(human(d))}</span>
    <strong>${count(desks[d])}</strong></div>`).join('')
  const inventoryHTML = inventory ? Object.entries(inventory).map(([k,v]) =>
    `<div class="diagnostic-desk"><span>${escapeHTML(human(k))}</span><strong>${count(v)}</strong></div>`
  ).join('') : '<p>Assignment counts were not available for this edition.</p>'
  const evidence = edition.evidenceHolds
  const evidenceHTML = evidence ? `<section class="panel diagnostic-section">
    <h3>Evidence holds</h3><p class="diagnostic-note">Held writer assignments requiring independent retrieved sources.</p>
    <div class="diagnostic-desk-list">${[
      ['Held', evidence.held], ['No usable reports', evidence.no_usable_reports],
      ['One usable report', evidence.one_usable_report], ['Publisher briefs only', evidence.briefs_only],
      ['Review independence', evidence.review_independence]
    ].map(([label,value]) => `<div class="diagnostic-desk"><span>${escapeHTML(label)}</span><strong>${count(value)}</strong></div>`).join('')}</div>
  </section>` : ''
  const quality = report.articleQuality
  const ratio = (part, total) => Number.isFinite(part) && Number.isFinite(total)
    ? `${count(part)} / ${count(total)}` : 'Unavailable'
  const coverageRows = [
    ['With sources', ratio(quality?.sourceArticles, quality?.sourceFieldsAvailable)],
    ['With 2+ distinct sources', ratio(quality?.multiSourceArticles, quality?.sourceIdFieldsAvailable)],
    ['With paragraph citations', ratio(quality?.citationArticles, quality?.citationFieldsAvailable)],
    ['Cited paragraphs', ratio(quality?.citedParagraphs, quality?.paragraphsMeasured)],
    ['Unknown citation IDs', ratio(quality?.unknownCitationArticles, quality?.citationIntegrityAvailable)],
    ['Source order mismatches', ratio(quality?.citationOrderMismatchArticles, quality?.citationIntegrityAvailable)],
    ['With recorded images', ratio(quality?.imageArticles, quality?.imageFieldsAvailable)],
    ['Repeated headlines', ratio(quality?.duplicateHeadlines, quality?.headlineFieldsAvailable)]
  ]
  const words = ['under 150','150–299','300–599','600 or more']
  const wordMax = Math.max(1, ...words.map(k => Number(quality?.wordDistribution?.[k]) || 0))
  const qualityHTML = quality && ['complete','partial'].includes(quality.status) ? `
    <section class="panel diagnostic-section">
      <div class="diagnostic-section-heading"><h3>Article quality</h3>
        ${statusPill(quality.status === 'complete' ? 'Complete sample' : 'Partial sample', quality.status === 'complete' ? 'good' : 'warn')}</div>
      <p class="diagnostic-note">Matched ${ratio(quality.sampledArticles, quality.editionArticles)} edition articles. Counts use stored records.</p>
      <div class="diagnostic-columns">
        <div><h4>Coverage</h4><table class="diagnostic-coverage"><thead><tr><th>Measure</th><th>Count / measured</th></tr></thead>
          <tbody>${coverageRows.map(([label,value]) => `<tr><td>${escapeHTML(label)}</td><td>${value}</td></tr>`).join('')}</tbody></table></div>
        <div><h4>Word counts</h4><div class="diagnostic-word-bars">
          ${words.map(label => {const value = Number(quality.wordDistribution?.[label]) || 0
            return `<div class="diagnostic-word-row"><span>${escapeHTML(label)}</span><div class="diagnostic-word-track" aria-hidden="true"><i style="width:${Math.min(100, Math.max(0, 100*value/wordMax))}%"></i></div><strong>${count(value)}</strong></div>`}).join('')}
        </div></div>
      </div>
      <p class="diagnostic-note">Missing citation fields are excluded from coverage. Recorded images may be suppressed by current rights checks. Search is limited to 200 records on the publication date.</p>
    </section>` : `<section class="panel diagnostic-section"><h3>Article quality</h3>
      <p class="diagnostic-note">${escapeHTML(quality?.reason || 'Article metrics are unavailable.')}</p></section>`
  reportNode.innerHTML = `<div class="diagnostic-summary">
    ${metrics.map(([label,value]) => `<div class="metric-card"><span class="metric-label">${escapeHTML(label)}</span><strong class="metric-value">${typeof value === 'string' ? escapeHTML(value) : count(value)}</strong></div>`).join('')}
  </div>
  <div class="diagnostic-report-grid"><section class="panel diagnostic-section"><div class="diagnostic-section-heading"><h3>Quality flags <span class="muted">(${warnings.length} to review)</span></h3>
    ${statusPill(edition.state, edition.state === 'held' ? 'warn' : 'good')}</div>
    <ul class="diagnostic-flags">${flagHTML}</ul>
    ${otherFlags.length ? `<details class="diagnostic-extra"><summary>Additional signals (${otherFlags.length})</summary><ul class="diagnostic-flags">${flagRows(otherFlags)}</ul></details>` : ''}
  </section>
  <div class="diagnostic-side"><section class="panel diagnostic-section"><h3>Desk approvals</h3>
      <p class="diagnostic-note">Counts recorded in the edition plan.</p>
      <div class="diagnostic-desk-list">${deskHTML}</div>
    </section>
    <section class="panel diagnostic-section"><h3>Assignment inventory</h3>
      <p class="diagnostic-note">Current assignment versions for this edition.</p>
      <div class="diagnostic-desk-list">${inventoryHTML}</div>
    </section>
    ${evidenceHTML}</div>
  </div>${qualityHTML}`
}

function paintReport(root=current()) {
  if (!root?.isConnected) return
  renderReport(root)
  const error = root.querySelector('[data-diagnostic-error]')
  error.hidden = !state.error
  error.textContent = state.error
}

const api = (path, body) => window.pagerJSON(path, body, 'The diagnostic request failed.')

export async function loadDiagnostics(root=current()) {
  if (!root) return
  const request = ++state.request
  state.loading = true
  state.error = ''
  paintReport(root)
  try {
    const suffix = state.slot ? '?slot=' + encodeURIComponent(state.slot) : ''
    const report = await api('/api/diagnostics' + suffix)
    if (request !== state.request) return
    state.report = report
    state.slot = report?.edition?.slot || null
  } catch (error) {
    if (request !== state.request) return
    state.error = error.message || 'Unable to load edition diagnostics.'
    state.report = null
  } finally {
    if (request === state.request) {
      state.loading = false
      paintReport()
    }
  }
}

const boundReports = new WeakSet()
export function bindDiagnostics(root) {
  if (!root || boundReports.has(root)) return
  boundReports.add(root)
  root.addEventListener('change', event => {
    if (!event.target.matches('[data-diagnostic-slot]')) return
    state.slot = event.target.value
    loadDiagnostics(current())
  })
}

const assistant = {
  page:'Overview', status:null, statusAt:0, statusLoading:false, statusError:'',
  threads:[], activeId:0, nextId:1
}
const assistantCurrent = () => qs('[data-pager-assistant]')
const assistantRoot = root => root?.matches?.('[data-pager-assistant]') ? root : root?.querySelector?.('[data-pager-assistant]')
const assistantReady = () => !!assistant.status?.authenticated
const activeThread = () => assistant.threads.find(thread => thread.id === assistant.activeId)
function titleFor(thread) {
  const text=thread.messages.find(message=>message.role==='user')?.text.replace(/\s+/g,' ').trim() || 'New conversation'
  const end=text.length>64?text.lastIndexOf(' ',64):-1
  const title=text.length>64?text.slice(0,end>32?end:64)+'…':text
  return thread.branched?'Branch · '+title:title
}
function createThread(previous = {}) {
  if (assistant.threads.length >= 8) {
    const index = assistant.threads.findLastIndex(thread => !thread.busy && thread.id !== assistant.activeId)
    if (index < 0) return null
    assistant.threads.splice(index,1)
  }
  const thread = {id:assistant.nextId++, sessionId:null, slot:null, messages:[], busy:false, trace:[], draft:'', error:'', scrollTop:0, follow:true, ...previous}
  assistant.threads.unshift(thread)
  assistant.activeId = thread.id
  return thread
}
createThread()

// Render a small Markdown subset. Escape every text fragment before adding
// fixed markup, and leave links and HTML as ordinary text.
function formatAssistantText(text) {
  const inline = value => String(value).split(/(`[^`\n]+`|\*\*[^*\n]+\*\*)/g).map(part => {
    if (part.startsWith('`') && part.endsWith('`')) return '<code>' + escapeHTML(part.slice(1, -1)) + '</code>'
    if (part.startsWith('**') && part.endsWith('**')) return '<strong>' + escapeHTML(part.slice(2, -2)) + '</strong>'
    return escapeHTML(part)
  }).join('')
  const blocks = []
  let paragraph = [], items = [], listType = ''
  const flush = () => {
    if (paragraph.length) blocks.push('<p>' + inline(paragraph.join('\n')) + '</p>')
    if (items.length) blocks.push('<' + listType + '>' + items.map(item => '<li>' + inline(item) + '</li>').join('') + '</' + listType + '>')
    paragraph = []; items = []; listType = ''
  }
  const lines = String(text).split(/\r?\n/)
  const cells = line => line.trim().replace(/^\||\|$/g,'').split('|').map(cell=>cell.trim())
  for (let i=0; i<lines.length; i++) {
    const line=lines[i]
    if (/^\s*```/.test(line)) {
      flush();const code=[]
      while(i+1<lines.length&&!/^\s*```/.test(lines[i+1]))code.push(lines[++i])
      if(i+1<lines.length)i++
      blocks.push('<pre><code>'+escapeHTML(code.join('\n'))+'</code></pre>');continue
    }
    if (line.includes('|') && i+1<lines.length && /^\s*\|?\s*:?-{3,}:?\s*(?:\|\s*:?-{3,}:?\s*)+\|?\s*$/.test(lines[i+1])) {
      const head=cells(line);flush();i++;const rows=[]
      while(i+1<lines.length&&lines[i+1].includes('|')&&lines[i+1].trim()&&cells(lines[i+1]).length===head.length)rows.push(cells(lines[++i]))
      blocks.push('<div class="chat-table-scroll"><table><thead><tr>'+head.map(value=>'<th>'+inline(value)+'</th>').join('')+'</tr></thead><tbody>'+rows.map(row=>'<tr>'+row.map(value=>'<td>'+inline(value)+'</td>').join('')+'</tr>').join('')+'</tbody></table></div>');continue
    }
    const heading=/^#{1,4}\s+(.+)$/.exec(line)
    if(heading){flush();blocks.push('<h3>'+inline(heading[1])+'</h3>');continue}
    const match = /^\s*(?:([-*])|([0-9]+)\.)\s+(.+)$/.exec(line)
    if (!line.trim()) { flush(); continue }
    if (match) {
      const type = match[2] ? 'ol' : 'ul'
      if (paragraph.length || (listType && listType !== type)) flush()
      listType = type; items.push(match[3])
    } else {
      if (items.length) flush()
      paragraph.push(line)
    }
  }
  flush()
  return blocks.join('')
}

const suggestions = [
  ['Feed health', 'Which feeds have repeated failures, and what are the recorded reasons?'],
  ['Edition readiness', 'How close is the latest edition to its fresh-article target?'],
  ['Model quotas', 'Which model quotas or rate limits are affecting the pipeline?'],
  ['Article quality', 'Summarize the latest available article-quality measurements and review flags.']
]
const arrowUp = '<svg viewBox="0 0 24 24" width="18" height="18" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M12 19V5m-6 6 6-6 6 6"/></svg>'
const arrowDown = '<svg viewBox="0 0 24 24" width="16" height="16" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M12 5v14m-6-6 6 6 6-6"/></svg>'
const copyIcon = '<svg viewBox="0 0 24 24" width="15" height="15" fill="none" stroke="currentColor" stroke-width="1.65" stroke-linejoin="round" aria-hidden="true"><rect x="8" y="8" width="12" height="12" rx="2"/><path d="M16 8V6a2 2 0 0 0-2-2H6a2 2 0 0 0-2 2v8a2 2 0 0 0 2 2h2"/></svg>'
const historyIcon = '<svg viewBox="0 0 24 24" width="16" height="16" fill="none" stroke="currentColor" stroke-width="1.65" stroke-linecap="round" aria-hidden="true"><rect x="4" y="4" width="16" height="16" rx="2"/><path d="M9 4v16m3-11h5m-5 4h5"/></svg>'
const branchIcon = '<svg viewBox="0 0 24 24" width="15" height="15" fill="none" stroke="currentColor" stroke-width="1.65" stroke-linecap="round" aria-hidden="true"><circle cx="6" cy="6" r="2"/><circle cx="6" cy="19" r="2"/><circle cx="18" cy="6" r="2"/><path d="M6 8v9m12-9a9 9 0 0 1-9 9H6"/></svg>'
let paintedThread = null, paintedMessages = '', paintedHistory = ''

export function renderAssistant() {
  return `<div class="pager-assistant" data-pager-assistant data-mode="dock">
    <aside id="assistant-history" class="chat-history" aria-label="Conversation history">
      <div class="chat-history-head"><h2>Chats</h2><button type="button" class="chat-icon-button chat-history-close" data-chat-history-close aria-label="Close conversations" title="Close conversations">×</button></div><button type="button" class="chat-new-conversation" data-new-thread aria-label="New conversation"><span aria-hidden="true">+</span> New chat</button>
      <div class="chat-history-list" data-chat-history></div>
    </aside>
    <div class="chat-main"><div class="sr-only" role="status" data-chat-announcement></div>
      <div class="chat-toolbar">
        <div class="chat-heading"><strong data-chat-title>New conversation</strong><span class="chat-context-label" data-assistant-page></span></div>
        <div class="chat-toolbar-actions"><button type="button" class="chat-connection" data-chat-status title="Refresh Codex sign-in status"><span class="chat-status-dot"></span><span data-chat-status-text>Checking Codex…</span></button><button class="chat-icon-button" data-chat-history-toggle type="button" aria-label="Show conversations" aria-expanded="false" aria-controls="assistant-history" title="Conversations">${historyIcon}</button><button type="button" data-new-thread class="chat-icon-button chat-toolbar-new" aria-label="New conversation" title="New conversation">+</button></div>
      </div>
      <div class="chat-scroll-region"><div class="diagnostic-transcript" tabindex="0" aria-label="Chat conversation"><div class="chat-reading-column" data-chat-messages></div></div><button type="button" class="chat-jump" data-chat-jump hidden>${arrowDown} Latest</button></div>
      <div class="chat-composer-area"><div class="chat-composer-inner"><div data-chat-error class="chat-error" role="alert" hidden></div>
        <form class="diagnostic-compose chat-composer" data-chat-form><label class="sr-only" for="diagnostic-question">Ask Pager</label><textarea id="diagnostic-question" data-chat-input maxlength="1500" rows="1" placeholder="Ask about newsroom analytics…"></textarea><div class="chat-composer-actions"><span class="chat-model-label">Codex · ChatGPT</span><span data-chat-count class="chat-count" hidden></span><button type="submit" class="chat-send" aria-label="Send message" title="Send message (Enter)">${arrowUp}</button></div></form>
        <div class="chat-composer-note">Enter to send · Shift+Enter for a new line<span class="chat-data-note">Aggregate analytics are sent to your signed-in Codex service.</span></div>
      </div></div>
    </div>
  </div>`
}

export function setAssistantPage(page) {
  if (page !== 'Assistant') assistant.page = String(page || 'Workspace').slice(0,80)
  paintAssistant()
}
export function setAssistantMode(mode) {
  const root = assistantCurrent()
  if (!root) return
  const next=mode==='full'?'full':'dock'
  if(root.dataset.mode===next){paintAssistant(root);return}
  root.dataset.mode=next
  root.classList.remove('history-open')
  root.querySelector('[data-chat-history-toggle]')?.setAttribute('aria-expanded','false')
  paintAssistant(root,true)
  fitComposer(root.querySelector('[data-chat-input]'))
}
function fitComposer(input) {
  input.style.height = 'auto'
  const minimum=input.closest('[data-mode="dock"]')?36:44
  input.style.height=Math.min(144,Math.max(minimum,input.scrollHeight))+'px'
}
function scrollToLatest(root, smooth=false) {
  const viewport = root.querySelector('.diagnostic-transcript')
  if (smooth && typeof viewport.scrollTo === 'function' && !matchMedia('(prefers-reduced-motion: reduce)').matches) viewport.scrollTo({top:viewport.scrollHeight,behavior:'smooth'})
  else viewport.scrollTop=viewport.scrollHeight
  activeThread().follow = true
  root.querySelector('[data-chat-jump]').hidden = true
}
function savePosition(root=assistantCurrent()) {
  if (!root||root.closest('[hidden]')) return
  const viewport = root.querySelector('.diagnostic-transcript')
  const thread = activeThread()
  thread.scrollTop=viewport.scrollTop
  thread.follow=viewport.scrollHeight-viewport.scrollTop-viewport.clientHeight<48
}
function threadHistory() {
  return assistant.threads.map(thread => `<button type="button" class="chat-history-item" data-thread-id="${thread.id}" aria-current="${thread.id===assistant.activeId?'true':'false'}"><span title="${escapeHTML(titleFor(thread))}">${escapeHTML(titleFor(thread))}</span>${thread.busy?'<i class="chat-history-busy" aria-label="Working"></i>':''}</button>`).join('')
}
function messageMarkup(thread) {
  if (!thread.messages.length) return `<div class="chat-welcome"><div class="chat-welcome-mark" aria-hidden="true"></div><h2>Ask Pager</h2><p>Explore newsroom data and investigate issues.</p><div class="chat-suggestions">${suggestions.map(([label,prompt],i)=>`<button type="button" data-suggestion="${i}" title="${escapeHTML(prompt)}">${label}</button>`).join('')}</div></div>`
  return thread.messages.map((message,index)=>{
    const reply=message.role==='assistant'
    return `<article class="chat-message" data-role="${reply?'assistant':'user'}">${reply?'<div class="chat-response-heading"><span class="chat-response-mark" aria-hidden="true"></span><span>Pager</span></div>':''}<div class="chat-message-text">${reply?formatAssistantText(message.text):escapeHTML(message.text)}</div><div class="chat-message-actions"><button type="button" class="chat-icon-button" data-copy-message="${index}" title="Copy message" aria-label="Copy message">${copyIcon}</button>${reply&&message.jobId?`<button type="button" class="chat-icon-button" data-checkpoint="${escapeHTML(message.jobId)}" title="Branch from this reply" aria-label="Branch from this reply" ${thread.busy?'disabled':''}>${branchIcon}<span>Branch</span></button>`:''}</div></article>`
  }).join('')
}
function paintAssistant(root=assistantCurrent(), force=false) {
  root=assistantRoot(root)
  if(!root?.isConnected)return
  const thread=activeThread(), viewport=root.querySelector('.diagnostic-transcript'), input=root.querySelector('[data-chat-input]')
  const history=threadHistory()
  if(history!==paintedHistory||force){root.querySelector('[data-chat-history]').innerHTML=history;paintedHistory=history}
  root.querySelector('[data-chat-title]').textContent=titleFor(thread)
  root.querySelector('[data-assistant-page]').textContent=thread.slot?`Edition · ${new Intl.DateTimeFormat('en-GB',{day:'numeric',month:'short',hour:'2-digit',minute:'2-digit',hourCycle:'h23',timeZone:'UTC',timeZoneName:'short'}).format(new Date(thread.slot))}`:assistant.page==='Diagnostics'?'Selected edition':'Newsroom analytics'
  const status=root.querySelector('[data-chat-status]')
  status.dataset.state=assistantReady()?'ready':assistant.statusLoading?'loading':'unavailable'
  root.querySelector('[data-chat-status-text]').textContent=assistantReady()?'Connected':assistant.statusLoading?'Connecting…':assistant.statusError?'Session unavailable':'Sign-in required'
  status.title=assistant.statusError||assistant.status?.message||'Refresh Codex connection status'
  status.setAttribute('aria-label',assistantReady()?'Codex connected':assistant.statusLoading?'Connecting to Codex':assistant.statusError?'Session unavailable; refresh connection':'Codex sign-in required')
  root.dataset.empty=String(!thread.messages.length)
  const key=JSON.stringify(thread.messages)
  if(paintedThread!==thread.id||key!==paintedMessages||force){
    const switched=paintedThread!==thread.id
    root.querySelector('[data-chat-messages]').innerHTML=messageMarkup(thread)+'<div class="chat-task" data-chat-task hidden></div>'
    paintedThread=thread.id;paintedMessages=key
    if(switched||force)viewport.scrollTop=thread.scrollTop
    if(thread.follow)scrollToLatest(root)
  }
  const task=root.querySelector('[data-chat-task]')
  task.hidden=!thread.busy
  const trace=thread.trace.at(-1)||'Working…'
  if(task.dataset.trace!==trace){task.dataset.trace=trace;task.innerHTML=`<span class="chat-working-dot"></span><span role="status">${escapeHTML(trace)}</span>`}
  if(thread.busy&&thread.follow)scrollToLatest(root)
  root.querySelector('[data-chat-jump]').hidden=thread.follow
  const error=root.querySelector('[data-chat-error]'), message=thread.error||assistant.statusError
  error.textContent=message;error.hidden=!message
  if(input.value!==thread.draft){input.value=thread.draft;fitComposer(input)}
  input.disabled=!assistantReady()||thread.busy
  const atLimit=thread.messages.filter(m=>m.role==='user').length>=6
  input.placeholder=atLimit?'Start a new conversation to continue.':'Ask about newsroom analytics…'
  input.disabled ||= atLimit
  root.querySelectorAll('[data-checkpoint]').forEach(button=>{button.disabled=thread.busy})
  root.querySelector('.chat-send').disabled=input.disabled||!thread.draft.trim()||assistant.threads.filter(t=>t.busy).length>=2
  const count=root.querySelector('[data-chat-count]');count.textContent=`${thread.draft.length} / 1500`;count.hidden=thread.draft.length<1200
}

export async function loadAssistant(root=assistantCurrent(), force=false) {
  root=assistantRoot(root);if(!root)return
  if(!force&&assistant.status&&Date.now()-assistant.statusAt<30000){paintAssistant(root);return}
  if(assistant.statusLoading)return
  assistant.statusLoading=true;assistant.statusError='';paintAssistant(root,true)
  try{assistant.status=await api('/api/diagnostics/status');assistant.statusAt=Date.now()}
  catch(error){assistant.status=null;assistant.statusError=error.message||'Unable to check local Codex.'}
  finally{assistant.statusLoading=false;paintAssistant()}
}
const sleep=ms=>new Promise(resolve=>setTimeout(resolve,ms))
async function sendQuestion(text) {
  const thread=activeThread(), question=text.trim().slice(0,1500)
  if(thread.busy||!assistantReady()||!question||assistant.threads.filter(t=>t.busy).length>=2||thread.messages.filter(m=>m.role==='user').length>=6)return
  thread.busy=true;thread.error='';thread.draft='';thread.follow=true;thread.trace=['Submitting question']
  const userMessage={role:'user',text:question};thread.messages.push(userMessage);paintAssistant()
  try {
    const slot=thread.sessionId?thread.slot:assistant.page==='Diagnostics'?selectedSlot():null
    const job=await api('/api/diagnostics/chat',{message:question,sessionId:thread.sessionId||undefined,slot:slot||undefined})
    thread.sessionId=job.sessionId;thread.slot=slot
    const started=Date.now();let result=job
    while(result.status==='running'){
      await sleep(1100)
      if(Date.now()-started>120000)throw Error('The response timed out. Start a new conversation before retrying.')
      result=await api('/api/diagnostics/chat/'+encodeURIComponent(job.jobId));thread.trace=result.trace?.length?result.trace:['Waiting for Codex'];if(activeThread()===thread)paintAssistant()
    }
    if(result.status!=='completed')throw Error(result.error||'The assistant could not complete the request.')
    thread.slot=result.slot||thread.slot;thread.messages.push({role:'assistant',text:result.answer||'',jobId:job.jobId})
    if(activeThread()===thread){const announcement=assistantCurrent()?.querySelector('[data-chat-announcement]');if(announcement)announcement.textContent='Pager replied.'}
  }catch(error){thread.error=error.message||'Unable to complete the request.';if(thread.messages.at(-1)===userMessage)thread.messages.pop();thread.draft=question}
  finally{thread.busy=false;thread.trace=[];paintAssistant()}
}

const boundAssistants=new WeakSet()
export function bindAssistant(root) {
  root=assistantRoot(root);if(!root||boundAssistants.has(root))return
  boundAssistants.add(root)
  const viewport=root.querySelector('.diagnostic-transcript')
  viewport.addEventListener('scroll',()=>{savePosition(root);root.querySelector('[data-chat-jump]').hidden=activeThread().follow},{passive:true})
  root.addEventListener('input',event=>{if(event.target.matches('[data-chat-input]')){activeThread().draft=event.target.value;fitComposer(event.target);paintAssistant(root)}})
  root.addEventListener('keydown',event=>{if(event.key==='Escape'&&root.classList.contains('history-open')){event.stopPropagation();root.classList.remove('history-open');const toggle=root.querySelector('[data-chat-history-toggle]');toggle.setAttribute('aria-expanded','false');toggle.focus();return}if(event.target.matches('[data-chat-input]')&&event.key==='Enter'&&!event.shiftKey&&!event.isComposing){event.preventDefault();sendQuestion(event.target.value)}})
  root.addEventListener('submit',event=>{if(event.target.matches('[data-chat-form]')){event.preventDefault();sendQuestion(event.target.querySelector('[data-chat-input]').value)}})
  root.addEventListener('click',async event=>{
    const target=event.target.closest('button');
    if(root.classList.contains('history-open')&&!event.target.closest('.chat-history,[data-chat-history-toggle]')){root.classList.remove('history-open');root.querySelector('[data-chat-history-toggle]').setAttribute('aria-expanded','false')}
    if(!target)return
    const thread=activeThread()
    if(target.matches('[data-new-thread]')){
      if(!thread.messages.length&&!thread.busy&&!thread.draft){root.classList.remove('history-open');root.querySelector('[data-chat-history-toggle]').setAttribute('aria-expanded','false');root.querySelector('[data-chat-input]').focus();return}
      savePosition(root);if(createThread()){root.classList.remove('history-open');root.querySelector('[data-chat-history-toggle]').setAttribute('aria-expanded','false');paintAssistant(root,true);root.querySelector('[data-chat-input]').focus()}
    }else if(target.matches('[data-thread-id]')){
      savePosition(root);assistant.activeId=Number(target.dataset.threadId);root.classList.remove('history-open');root.querySelector('[data-chat-history-toggle]').setAttribute('aria-expanded','false');paintAssistant(root,true)
    }else if(target.matches('[data-chat-history-close]')){
      root.classList.remove('history-open');const toggle=root.querySelector('[data-chat-history-toggle]');toggle.setAttribute('aria-expanded','false');toggle.focus()
    }else if(target.matches('[data-chat-history-toggle]')){
      const opened=root.classList.toggle('history-open');target.setAttribute('aria-expanded',String(opened))
    }else if(target.matches('[data-suggestion]')){
      thread.draft=suggestions[Number(target.dataset.suggestion)]?.[1]||'';paintAssistant(root);root.querySelector('[data-chat-input]').focus()
    }else if(target.matches('[data-chat-jump]'))scrollToLatest(root,true)
    else if(target.matches('[data-chat-status]'))loadAssistant(root,true)
    else if(target.matches('[data-copy-message]')){
      try{await navigator.clipboard.writeText(thread.messages[Number(target.dataset.copyMessage)].text);target.title='Copied';target.setAttribute('aria-label','Copied');target.dataset.copied='true';setTimeout(()=>{target.title='Copy message';target.setAttribute('aria-label','Copy message');delete target.dataset.copied},1500)}catch{thread.error='Clipboard unavailable.';paintAssistant(root)}
    }else if(target.matches('[data-checkpoint]')&&!thread.busy){
      const oldMessages=thread.messages.slice();thread.busy=true;thread.trace=['Restoring checkpoint'];paintAssistant(root)
      try{
        const fork=await api('/api/diagnostics/chat/checkpoint',{jobId:target.dataset.checkpoint})
        const messages=(fork.messages||[]).map((message,i)=>({role:message.role,text:message.text,jobId:oldMessages[i]?.text===message.text?oldMessages[i].jobId:undefined}))
        const prior=assistant.activeId
        if(!createThread({sessionId:fork.sessionId,slot:fork.slot,messages,branched:true}))thread.error='Conversation limit reached.'
        else if(prior!==thread.id)assistant.activeId=prior
      }catch(error){thread.error=error.message||'This checkpoint is unavailable.'}
      finally{thread.busy=false;thread.trace=[];paintAssistant(root,true)}
    }
  })
  paintAssistant(root,true)
}
