// Exercise routing and asynchronous cache updates without a browser or network.
const assert = require('node:assert/strict');
const fs = require('node:fs');
const vm = require('node:vm');

class Element {
  constructor() {
    this.children = [];
    this.dataset = {};
    this.classList = {toggle(){}, add(){}, remove(){}};
    this.attributes = {};
    this.nodes = new Map();
    this.html = '';
  }
  set innerHTML(value) { this.html = value; this.children = []; }
  get innerHTML() { return this.html; }
  get childElementCount() { return this.children.length || Number(!!this.html); }
  querySelector(selector) {
    if (selector.startsWith('[data-table-tab]') || selector.startsWith('details[')) return null;
    if (!this.nodes.has(selector)) this.nodes.set(selector, new Element());
    return this.nodes.get(selector);
  }
  querySelectorAll() { return []; }
  insertAdjacentHTML() {}
  setAttribute(name, value) { this.attributes[name] = value; }
  addEventListener() {}
  replaceChildren() { this.children = []; this.html = ''; }
  append(node) { this.children.push(node); }
  contains(node) { return this.children.includes(node); }
}

const elements = new Map(), pending = [], mounts = [], renders = [];
const document = {
  body: new Element(), documentElement: new Element(), activeElement: null,
  querySelector(selector) {
    if (!elements.has(selector)) elements.set(selector, new Element());
    return elements.get(selector);
  },
  createElement() { return new Element(); },
  addEventListener() {}
};
const location = {hash:'#Overview'};
const window = {
  scrollY: 0, scrollTo() {}, addEventListener() {},
  pagerJSON(path) {
    if (path === '/api/workspace') return Promise.resolve({});
    return new Promise((resolve, reject) => pending.push({path,resolve,reject}));
  }
};
const context = {
  document, window, location, Date, Map, Set, URLSearchParams, encodeURIComponent, decodeURIComponent,
  localStorage:{getItem(){return null;},setItem(){}},
  matchMedia:()=>({matches:false,addEventListener(){}}),
  icon:()=>'', esc:String,
  renderOverview:()=>'', bindOverview(){},
  renderView:(page,data)=>{renders.push({page,data});return '<div>View</div>';},
  bindViews(){}, renderDiagnostics:()=>'', bindDiagnostics(){}, loadDiagnostics(){},
  renderAssistant:()=>'', bindAssistant(){}, loadAssistant(){}, setAssistantPage(){}, setAssistantMode(){},
  renderTools:page=>'<div>'+page+'</div>',
  bindTools:(node,page)=>mounts.push({node,page}),
  setTimeout
};
const source = fs.readFileSync(process.argv[2], 'utf8').replace(/^import .*;\n/gm, '');
vm.runInNewContext(source+'\nglobalThis.pager = {route, refresh, cache, displayData, getPage, get routeOptions(){return routeOptions;}};', context);
const flush = () => new Promise(resolve => setImmediate(resolve));
const navigate = name => {location.hash='#'+encodeURIComponent(name);context.pager.route();};
const take = path => {
  const index = pending.findIndex(request => request.path === path);
  assert.notEqual(index,-1,'Missing request '+path);
  return pending.splice(index,1)[0];
};

(async()=>{
  const overview = take('/api/views/overview');
  navigate('Models');
  const pipeline = take('/api/views/pipeline');
  overview.resolve({counts:{reports:1}});
  pipeline.resolve({stages:[{stage:'compact'}],models:[{role:'compact'}]});
  await flush();
  assert.equal(context.pager.cache.has('overview'),false,'late page response is ignored');
  assert.equal(context.pager.cache.has('pipeline'),true);
  const detailed = take('/api/views/analytics');
  navigate('Pipeline');
  navigate('Models');
  assert.equal(pending.length,0,'Models shares the Pipeline snapshot');
  detailed.resolve({complete:false,stages:[{stage:'partial'}],quotas:[{model:'detail'}]});
  await flush();
  const data = context.pager.displayData();
  assert.equal(data.analytics.stages[0].stage,'compact');
  assert.equal(data.analytics.quotas[0].model,'detail');
  assert.equal(renders.at(-1).page,'Models');
  location.hash='#Models?records=deferrals';
  context.pager.route();
  assert.equal(context.pager.getPage(),'Models');
  assert.equal(context.pager.routeOptions.records,'deferrals');
  assert.equal(pending.length,0,'Deep links reuse the existing pipeline cache');

  navigate('SQL Editor');
  const sql = mounts[0].node;
  sql.draft = 'SELECT 1';
  navigate('Terminal');
  navigate('SQL Editor');
  assert.equal(mounts.length,2,'each tool is bound once');
  assert.equal(elements.get('#content').children[0],sql);
  assert.equal(sql.draft,'SELECT 1');

  navigate('Overview');
  const first = take('/api/views/overview');
  context.pager.refresh();
  const second = take('/api/views/overview');
  second.resolve({counts:{reports:2}});
  first.resolve({counts:{reports:1}});
  await flush();
  assert.equal(context.pager.cache.get('overview').value.counts.reports,2,'newer refresh wins');
  take('/api/views/analytics').resolve({complete:true});
  await flush();
  assert.equal(pending.length,0);
})().catch(error=>{console.error(error);process.exitCode=1;});
