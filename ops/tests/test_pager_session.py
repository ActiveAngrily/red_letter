import shutil
import subprocess
from pathlib import Path
import unittest

ROOT = Path(__file__).resolve().parents[2]
NODE = shutil.which("node")


@unittest.skipUnless(NODE, "Node is required to test the browser session")
class PagerSessionTests(unittest.TestCase):
    def test_launch_link_and_same_tab_relaunch(self):
        script = r"""
const assert = require('node:assert/strict');
const fs = require('node:fs');
const vm = require('node:vm');
const source = fs.readFileSync(process.argv[1], 'utf8');
const values = new Map();
let hashHandler, reloads = 0, requests = [];
const location = {origin:'http://127.0.0.1:8765', pathname:'/', search:'',
  hash:'#pager-key=' + 'a'.repeat(43), reload(){reloads++;}};
const sessionStorage = {getItem:k=>values.get(k) || null, setItem:(k,v)=>values.set(k,v)};
const history = {replaceState(){location.hash='';}};
const window = {addEventListener:(name, callback)=>{if(name==='hashchange') hashHandler=callback;}};
const context = {window, location, sessionStorage, history, URL, Headers,
  fetch:(url, options)=>{requests.push({url, options}); return Promise.resolve({ok:true});},
  setTimeout, document:{querySelector:()=>null}};
vm.runInNewContext(source, context);
assert.equal(location.hash, '');
assert.equal(values.get('pager.launchCapability'), 'a'.repeat(43));
window.pagerFetch('/api/views/overview');
assert.equal(requests[0].options.headers.get('Authorization'), 'Bearer ' + 'a'.repeat(43));
location.hash = '#pager-key=' + 'b'.repeat(43);
hashHandler();
assert.equal(location.hash, '');
assert.equal(values.get('pager.launchCapability'), 'b'.repeat(43));
assert.equal(reloads, 1);
window.pagerFetch('/api/session');
assert.equal(requests[1].options.headers.get('Authorization'), 'Bearer ' + 'b'.repeat(43));
location.hash = '#Overview';
hashHandler();
assert.equal(reloads, 1);
(async()=>{
  await assert.rejects(window.pagerFetch('https://example.test/api/session'));
  await assert.rejects(window.pagerFetch('/outside-api'));
})().catch(error=>{console.error(error); process.exitCode=1;});
"""
        result = subprocess.run([NODE, "-e", script, str(ROOT / "ops/pager/web/session.js")],
                                text=True, capture_output=True, timeout=10, check=False)
        self.assertEqual(result.returncode, 0, result.stderr)

    def test_json_requests_share_csrf_and_keep_safe_errors(self):
        script = r"""
const assert = require('node:assert/strict');
const fs = require('node:fs');
const vm = require('node:vm');
const location = {origin:'http://127.0.0.1:8765', pathname:'/', search:'',
  hash:'#pager-key=' + 'a'.repeat(43), reload(){}};
let onHash, requests = [], replies = [];
const window = {addEventListener:(_, handler)=>{onHash=handler;}};
const context = {window, location, URL, Headers, setTimeout,
  sessionStorage:{getItem:()=>null, setItem(){}},
  history:{replaceState(){location.hash='';}},
  document:{querySelector:()=>null},
  fetch:async (url, options)=>{
    requests.push({url, options});
    const reply = replies.shift();
    return {ok:reply.status === 200, status:reply.status, json:async ()=>{
      if (reply.invalid) throw Error('invalid JSON');
      return reply.body;
    }};
  }};
vm.runInNewContext(fs.readFileSync(process.argv[1], 'utf8'), context);
(async()=>{
  replies.push({status:200,body:{data:{csrfToken:'csrf'}}},
    {status:200,body:{data:1}}, {status:200,body:{data:2}});
  assert.deepEqual(await Promise.all([
    window.pagerJSON('/api/sql',{query:'SELECT 1'}),
    window.pagerJSON('/api/terminal',{command:'uptime'})
  ]), [1,2]);
  assert.equal(requests.length,3);
  assert.equal(requests[0].url.pathname,'/api/session');
  for (const {options} of requests.slice(1)) {
    assert.equal(options.method,'POST');
    assert.equal(options.headers.get('X-Pager-CSRF'),'csrf');
    assert.equal(options.headers.get('Authorization'),'Bearer ' + 'a'.repeat(43));
    assert.equal(options.credentials,'omit');
    assert.equal(options.redirect,'error');
  }
  replies.push({status:403,body:{error:'Session expired'}});
  await assert.rejects(window.pagerJSON('/api/sql',{}), /Session expired/);
  replies.push({status:200,body:{data:{csrfToken:'new'}}}, {status:200,body:{data:3}});
  assert.equal(await window.pagerJSON('/api/sql',{}),3);
  assert.equal(requests.at(-1).options.headers.get('X-Pager-CSRF'),'new');
  replies.push({status:200,invalid:true});
  await assert.rejects(window.pagerJSON('/api/views/overview',undefined,'Safe fallback'), /Safe fallback/);
  location.hash='#pager-key='+'b'.repeat(43);onHash();
  replies.push({status:200,body:{data:{csrfToken:'relaunched'}}}, {status:200,body:{data:4}});
  assert.equal(await window.pagerJSON('/api/sql',{}),4);
  assert.equal(requests.at(-1).options.headers.get('X-Pager-CSRF'),'relaunched');
  assert.equal(requests.at(-1).options.headers.get('Authorization'),'Bearer '+'b'.repeat(43));
  await assert.rejects(window.pagerJSON('https://example.test/api/sql',{}));
})().catch(error=>{console.error(error);process.exitCode=1;});
"""
        result = subprocess.run([NODE, "-e", script, str(ROOT / "ops/pager/web/session.js")],
                                text=True, capture_output=True, timeout=10, check=False)
        self.assertEqual(result.returncode, 0, result.stderr)

    def test_sql_editor_tokenization_format_and_completion(self):
        script = r"""
const fs = require('node:fs');
const assert = require('node:assert/strict');
const source = fs.readFileSync(process.argv[1], 'utf8').replace(
  "import {escapeHTML} from './icons.js';",
  "const escapeHTML = s => String(s).replaceAll('&','&amp;').replaceAll('<','&lt;').replaceAll('>','&gt;');"
);
(async () => {
  const {highlightSQL,formatSQL,completions} = await import('data:text/javascript;base64,' + Buffer.from(source).toString('base64'));
  const schemas = {newsroom_jobs:['id','state','reason']};
  assert.match(highlightSQL("select '<script>' from newsroom_jobs",[]), /&lt;script&gt;/);
  assert.equal(formatSQL("select id, 'select from' from newsroom_jobs where state = 'held'"),
    "SELECT id, 'select from'\nFROM newsroom_jobs\nWHERE state = 'held'");
  assert.equal(completions('SELCET',6,['newsroom_jobs'],schemas,[])[0].value,'SELECT');
  assert.equal(completions('SELECT * FROM news',18,['newsroom_jobs'],schemas,[])[0].value,'newsroom_jobs');
  assert.equal(completions('SELECT sta',10,['newsroom_jobs'],schemas,[])[0].value,'state');
  assert.deepEqual(completions("SELECT 'sta",11,['newsroom_jobs'],schemas,[]),[]);
})().catch(error => {console.error(error);process.exitCode=1;});
"""
        result = subprocess.run([NODE, "-e", script, str(ROOT / "ops/pager/web/sql_editor.js")],
                                text=True, capture_output=True, timeout=10, check=False)
        self.assertEqual(result.returncode, 0, result.stderr)

    def test_browser_cache_and_navigation(self):
        result = subprocess.run([NODE, str(ROOT / "ops/tests/pager_browser.cjs"),
                                 str(ROOT / "ops/pager/web/app.js")],
                                text=True, capture_output=True, timeout=10, check=False)
        self.assertEqual(result.returncode, 0, result.stderr)


if __name__ == "__main__":
    unittest.main()
