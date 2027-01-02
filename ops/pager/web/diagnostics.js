// Edition diagnostics and local Codex chat. All model text is rendered as text.
const escapeHTML = value => String(value ?? '').replace(/[&<>"']/g, c => ({
  '&':'&amp;', '<':'&lt;', '>':'&gt;', '"':'&quot;', "'":'&#39;'
})[c])
const state = {
  report: null, slot: null, loading: false, error: '', request: 0
}
const deskNames = ['world','india','politics','business','tech','sports','culture']
const human = value => String(value ?? '').replaceAll('_',' ').replace(/^./, c => c.toUpperCase())
const count = value => Number.isFinite(value) ? value.toLocaleString() : 'Unavailable'
const date = value => {
  const d = new Date(value)
  return Number.isNaN(d.valueOf()) ? String(value ?? '') : d.toLocaleString(undefined, {
    year:'numeric', month:'short', day:'numeric', hour:'2-digit', minute:'2-digit', timeZoneName:'short'
  })
}
const qs = selector => document.querySelector(selector)
const current = () => qs('[data-diagnostic-workspace]')
const selectedSlot = () => state.report?.edition?.slot || null
const statusPill = (text, tone='neutral') => `<span class="status-pill" data-tone="${tone}">${escapeHTML(human(text))}</span>`

export function renderDiagnostics() {
  return `<div class="diagnostic-workspace" data-diagnostic-workspace>
    <div class="diagnostic-toolbar">
      <p class="diagnostic-description">Review edition capacity, desk coverage and article quality.</p>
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
    reportNode.innerHTML = '<div class="panel empty-state">No edition report is available.</div>'
    return
  }
  const choices = report.availablePlans || []
  const selected = selectedSlot()
  // An explicitly selected historic edition can be outside the recent list.
  const options = choices.some(p => p.slot === selected) || !selected
    ? choices : [{slot:selected, state:report.edition?.state}, ...choices]
  slot.innerHTML = options.length ? options.map(p =>
    `<option value="${escapeHTML(p.slot)}" ${p.slot === selected ? 'selected' : ''}>${escapeHTML(date(p.slot))} · ${escapeHTML(human(p.state))}</option>`
  ).join('') : '<option>No edition plans</option>'
  slot.disabled = state.loading || !options.length
  const edition = report.edition
  if (!edition) {
    reportNode.innerHTML = '<div class="panel empty-state">No edition plans are available for analysis.</div>'
    return
  }
  const m = report.metrics || {}
  const metrics = [
    ['Fresh approvals', m.approvedNew], ['Target', m.requested],
    ['Distinct approvals', m.distinctApproved], ['Shortfall', m.shortfall],
    ['Commissioned', m.commissioned], ['Held assignments', m.heldStories]
  ]
  const flags = report.flags || []
  const desks = edition.desks || {}
  const inventory = edition.inventory
  const flagHTML = flags.length ? flags.map(f => `<li class="diagnostic-flag">
    ${statusPill(f.level === 'good' ? 'Recorded' : f.level === 'warning' ? 'Review' : 'Unavailable',
                 f.level === 'good' ? 'good' : f.level === 'warning' ? 'warn' : 'neutral')}
    <div><strong>${escapeHTML(f.title)}</strong><p>${escapeHTML(f.detail)}</p></div>
  </li>`).join('') : '<li class="empty-state">No flags were derived from the available data.</li>'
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
    ${metrics.map(([label,value]) => `<div class="metric-card"><span class="metric-label">${escapeHTML(label)}</span><strong class="metric-value">${count(value)}</strong></div>`).join('')}
  </div>
  <section class="panel diagnostic-section"><div class="diagnostic-section-heading"><h3>Quality flags</h3>
    ${statusPill(edition.state, edition.state === 'held' ? 'warn' : 'good')}</div>
    <ul class="diagnostic-flags">${flagHTML}</ul>
    <p class="diagnostic-note">Flags use recorded plan, assignment and sampled article measurements.</p>
  </section>
  <div class="diagnostic-columns">
    <section class="panel diagnostic-section"><h3>Desk approvals</h3>
      <p class="diagnostic-note">Counts recorded in the edition plan.</p>
      <div class="diagnostic-desk-list">${deskHTML}</div>
    </section>
    <section class="panel diagnostic-section"><h3>Assignment inventory</h3>
      <p class="diagnostic-note">Current assignment versions for this edition.</p>
      <div class="diagnostic-desk-list">${inventoryHTML}</div>
    </section>
  </div>${qualityHTML}${evidenceHTML}`
}

function paintReport(root=current()) {
  if (!root?.isConnected) return
  renderReport(root)
  const error = root.querySelector('[data-diagnostic-error]')
  error.hidden = !state.error
  error.textContent = state.error
}

async function api(path, body) {
  const options = {cache:'no-store'}
  if (body !== undefined) {
    const session = await api('/api/session')
    options.method = 'POST'
    options.headers = {'Content-Type':'application/json', 'X-Pager-CSRF':session.csrfToken}
    options.body = JSON.stringify(body)
  }
  const response = await window.pagerFetch(path, options)
  const payload = await response.json().catch(() => ({}))
  if (!response.ok) throw Error(payload.error || 'The diagnostic request failed.')
  return payload.data
}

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
  page:'Workspace', status:null, statusAt:0, statusLoading:false,
  sessionId:null, slot:null, messages:[], busy:false, trace:[], draft:'', error:''
}
const assistantCurrent = () => qs('[data-pager-assistant]')
const assistantRoot = root => root?.matches?.('[data-pager-assistant]') ? root : root?.querySelector?.('[data-pager-assistant]')
const assistantReady = () => !!assistant.status?.authenticated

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
  for (const line of String(text).split(/\r?\n/)) {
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

export function renderAssistant() {
  return '<div class="pager-assistant" data-pager-assistant></div>'
}

export function setAssistantPage(page) {
  assistant.page = String(page || 'Workspace').slice(0, 80)
  const label = assistantCurrent()?.querySelector('[data-assistant-page]')
  if (label) label.textContent = assistant.page
}

function paintAssistant(root=assistantCurrent()) {
  root = assistantRoot(root)
  if (!root?.isConnected) return
  const codex = assistant.status
  const messageHTML = assistant.messages.map(m => {
    const checkpoint = m.role === 'assistant' && m.jobId
      ? `<button type="button" class="diagnostic-checkpoint" data-checkpoint="${escapeHTML(m.jobId)}" ${assistant.busy ? 'disabled' : ''}>◇ Continue from checkpoint</button>` : ''
    return `<div class="diagnostic-message" data-role="${m.role === 'user' ? 'user' : 'assistant'}">
      <div class="diagnostic-message-label">${m.role === 'user' ? 'You' : 'Pager assistant'}</div>
      <div class="diagnostic-message-text">${m.role === 'user' ? escapeHTML(m.text) : formatAssistantText(m.text)}</div>${checkpoint}</div>`
  }).join('')
  const trace = assistant.trace.length ? `<div class="diagnostic-trace" role="status">${escapeHTML(assistant.trace.join(' · '))}</div>` : ''
  root.innerHTML = `<div class="assistant-context"><span>Context</span><strong data-assistant-page>${escapeHTML(assistant.page)}</strong></div>
    <div class="assistant-status">${statusPill(codex?.authenticated ? 'ChatGPT signed in' : 'Unavailable', codex?.authenticated ? 'good' : 'warn')}
      <span>${escapeHTML(codex?.message || (assistant.statusLoading ? 'Checking local Codex…' : 'Codex status unavailable.'))}</span></div>
    <div class="assistant-thread-head"><span>Conversation</span>
      <button type="button" class="button-secondary" data-new-thread ${assistant.busy || !assistant.messages.length ? 'disabled' : ''}>New thread</button></div>
    <div class="diagnostic-transcript" aria-live="polite">
      ${messageHTML || '<p class="diagnostic-chat-empty">Ask about feeds, pipeline activity, model quotas or edition quality.</p>'}${trace}
    </div>
    ${assistant.error ? `<div class="diagnostic-error" role="alert">${escapeHTML(assistant.error)}</div>` : ''}
    <form class="diagnostic-compose" data-chat-form>
      <label for="diagnostic-question">Question</label>
      <textarea id="diagnostic-question" data-chat-input maxlength="1500" rows="3"
        placeholder="Ask about newsroom analytics…" ${!assistantReady() || assistant.busy ? 'disabled' : ''}>${escapeHTML(assistant.draft)}</textarea>
      <div class="diagnostic-compose-actions"><span>Enter to send</span>
        <button type="submit" class="button-primary" ${!assistantReady() || assistant.busy ? 'disabled' : ''}>${assistant.busy ? 'Working…' : 'Send'}</button></div>
      <p class="diagnostic-note">Aggregate analytics and your question are sent to your signed-in Codex service. Avoid including credentials.</p>
    </form>`
  const transcript = root.querySelector('.diagnostic-transcript')
  if (transcript) transcript.scrollTop = transcript.scrollHeight
}

export async function loadAssistant(root=assistantCurrent()) {
  root = assistantRoot(root)
  if (!root) return
  if (assistant.status && Date.now() - assistant.statusAt < 30000) {
    paintAssistant(root)
    return
  }
  if (assistant.statusLoading) return
  assistant.statusLoading = true
  assistant.error = ''
  paintAssistant(root)
  try {
    assistant.status = await api('/api/diagnostics/status')
    assistant.statusAt = Date.now()
  } catch (error) {
    assistant.status = null
    assistant.error = error.message || 'Unable to check local Codex.'
  } finally {
    assistant.statusLoading = false
    paintAssistant()
  }
}

function resetThread() {
  assistant.sessionId = null
  assistant.slot = null
  assistant.messages = []
  assistant.trace = []
  assistant.draft = ''
  assistant.error = ''
}

const sleep = ms => new Promise(resolve => setTimeout(resolve, ms))
async function sendQuestion(text) {
  if (assistant.busy || !assistantReady() || !text.trim()) return
  const question = text.trim().slice(0, 1500)
  assistant.busy = true
  assistant.error = ''
  assistant.draft = ''
  assistant.trace = ['Submitting question']
  const userMessage = {role:'user', text:question}
  assistant.messages.push(userMessage)
  paintAssistant()
  try {
    // A thread retains its edition context across page navigation.
    const slot = assistant.sessionId ? assistant.slot : (assistant.page === 'Diagnostics' ? selectedSlot() : null)
    const job = await api('/api/diagnostics/chat', {message:question, sessionId:assistant.sessionId || undefined, slot:slot || undefined})
    assistant.sessionId = job.sessionId
    assistant.slot = slot
    const started = Date.now()
    let result = job
    while (result.status === 'running') {
      await sleep(1100)
      if (Date.now() - started > 120000) throw Error('The response timed out. Start a new thread before retrying.')
      result = await api('/api/diagnostics/chat/' + encodeURIComponent(job.jobId))
      assistant.trace = result.trace?.length ? result.trace : ['Waiting for Codex']
      paintAssistant()
    }
    if (result.status !== 'completed') throw Error(result.error || 'The assistant could not complete the request.')
    assistant.slot = result.slot || assistant.slot
    assistant.messages.push({role:'assistant', text:result.answer || '', jobId:job.jobId})
  } catch (error) {
    assistant.error = error.message || 'The assistant could not complete the request.'
    if (assistant.messages.at(-1) === userMessage) assistant.messages.pop()
    assistant.draft = question
  } finally {
    assistant.busy = false
    assistant.trace = []
    paintAssistant()
    assistantCurrent()?.querySelector('[data-chat-input]')?.focus()
  }
}

const boundAssistants = new WeakSet()
export function bindAssistant(root) {
  if (!root || boundAssistants.has(root)) return
  boundAssistants.add(root)
  root.addEventListener('input', event => {
    if (event.target.matches('[data-chat-input]')) assistant.draft = event.target.value
  })
  root.addEventListener('keydown', event => {
    if (event.target.matches('[data-chat-input]') && event.key === 'Enter' && !event.shiftKey && !event.isComposing) {
      event.preventDefault()
      sendQuestion(event.target.value)
    }
  })
  root.addEventListener('submit', event => {
    if (!event.target.matches('[data-chat-form]')) return
    event.preventDefault()
    sendQuestion(event.target.querySelector('[data-chat-input]').value)
  })
  root.addEventListener('click', async event => {
    const newThread = event.target.closest('[data-new-thread]')
    const checkpoint = event.target.closest('[data-checkpoint]')
    if (newThread && !assistant.busy) {
      resetThread()
      paintAssistant()
      assistantCurrent()?.querySelector('[data-chat-input]')?.focus()
    } else if (checkpoint && !assistant.busy) {
      assistant.busy = true
      assistant.error = ''
      paintAssistant()
      try {
        const fork = await api('/api/diagnostics/chat/checkpoint', {jobId:checkpoint.dataset.checkpoint})
        assistant.sessionId = fork.sessionId
        assistant.messages = (fork.messages || []).map(m => ({role:m.role, text:m.text}))
        assistant.slot = fork.slot
        assistant.draft = ''
      } catch (error) {
        assistant.error = error.message || 'This checkpoint is unavailable.'
      } finally {
        assistant.busy = false
        paintAssistant()
        assistantCurrent()?.querySelector('[data-chat-input]')?.focus()
      }
    }
  })
}
