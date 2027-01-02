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


if __name__ == "__main__":
    unittest.main()
