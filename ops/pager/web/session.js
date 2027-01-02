// The launch capability travels in the URL fragment, which HTTP never sends.
// Keep it scoped to this browser tab and remove it from the visible address.
(() => {
  if (typeof document !== 'undefined' && typeof matchMedia === 'function') {
    let theme = 'system';
    try { theme = localStorage.getItem('pager-theme') || 'system'; } catch {}
    document.documentElement.dataset.theme = theme === 'dark' ||
      (theme !== 'light' && matchMedia('(prefers-color-scheme: dark)').matches) ? 'dark' : 'light';
  }
  const storageKey = 'pager.launchCapability'
  let capability = null
  let csrfRequest = null
  function consumeLaunchLink() {
    const match = /^#pager-key=([A-Za-z0-9_-]{43})$/.exec(location.hash)
    if (!match) return false
    capability = match[1]
    csrfRequest = null
    let stored = false
    try {
      sessionStorage.setItem(storageKey, capability)
      stored = true
    } catch {
      // A browser that blocks storage can still use this page until it reloads.
    }
    history.replaceState(null, '', location.pathname + location.search)
    return stored
  }
  try {
    capability = sessionStorage.getItem(storageKey)
  } catch {
    // Storage may be disabled in a private browser context.
  }
  consumeLaunchLink()
  window.addEventListener('hashchange', () => {
    if (!/^#pager-key=([A-Za-z0-9_-]{43})$/.test(location.hash)) return
    const stored = consumeLaunchLink()
    // A new launch can reuse the same port in an existing tab. Clear stale
    // page state and make subsequent requests with the new capability.
    if (stored) location.reload()
    else setTimeout(() => document.querySelector('#refresh')?.click(), 0)
  })

  window.pagerFetch = (path, options = {}) => {
    const url = new URL(path, location.origin)
    if (url.origin !== location.origin || !url.pathname.startsWith('/api/')) {
      return Promise.reject(new Error('Pager only accepts local API requests.'))
    }
    if (!capability) {
      return Promise.reject(new Error('Open Pager using the private launch link printed in your terminal.'))
    }
    const headers = new Headers(options.headers)
    headers.set('Authorization', 'Bearer ' + capability)
    return fetch(url, {...options, headers, credentials: 'omit', redirect: 'error'})
  }

  window.pagerJSON = async (path, body, fallback = 'Request failed. Check the Pager session and retry.') => {
    const options = {cache: 'no-store'}
    if (body !== undefined) {
      if (!csrfRequest) {
        csrfRequest = window.pagerJSON('/api/session', undefined, 'Pager session unavailable.')
          .then(session => {
            if (!session?.csrfToken) throw Error('Pager session unavailable.')
            return session.csrfToken
          }).catch(error => { csrfRequest = null; throw error })
      }
      const csrf = await csrfRequest
      Object.assign(options, {method: 'POST', headers: {
        'Content-Type': 'application/json', 'X-Pager-CSRF': csrf
      }, body: JSON.stringify(body)})
    }
    const response = await window.pagerFetch(path, options)
    const result = await response.json().catch(() => null)
    if (response.status === 403 && body !== undefined) csrfRequest = null
    if (!response.ok || !result || !Object.prototype.hasOwnProperty.call(result, 'data')) {
      throw Error(typeof result?.error === 'string' ? result.error : fallback)
    }
    return result.data
  }
})()
