import assert from 'node:assert/strict';
import { createServer } from 'node:http';
import { spawn } from 'node:child_process';
import { once } from 'node:events';
import { randomUUID } from 'node:crypto';
import { writeFile, unlink } from 'node:fs/promises';
import sharp from 'sharp';

const date = '2026-12-06T12:00:00Z';
const source = { id: 'src', publisher: 'Source', url: 'https://example.org/story' };
const otherSource = { id: 'other', publisher: 'Second source', url: 'https://example.net/story' };
const filename = `integration-${randomUUID()}.png`;
const image = { url: `https://assets.example.org/media/${filename}`, alt: 'Fixture image' };
const card = { id: 'good', headline: 'Fixture story', kind: 'news', publishedAt: date, image };
const metadata = { id: 'edition', scheduledAt: date, publishedAt: date, isDelayed: false };
const groups = [{ id: 'g', heading: 'News', articles: [card] }];
const article = {
  ...card,
  revision: 1,
  updatedAt: date,
  bodyMarkdown: 'Full **story**.',
  sectionSlugs: ['world'],
  publicationByline: 'Desk',
  sources: [otherSource, source],
  corrections: [],
  relatedLiveId: 'event',
};
const live = {
  id: 'event',
  revision: 1,
  headline: 'Fixture live',
  summary: 'Live summary',
  status: 'active',
  publishedAt: date,
  updatedAt: date,
  updates: [{ id: 'update', publishedAt: date, text: 'Live update', sources: [source] }],
  relatedArticles: [card],
};
const briefing = {
  id: 'briefing',
  updatedAt: date,
  items: [
    {
      id: 'item',
      headline: 'Briefing live link',
      summary: 'Briefing summary',
      target: { kind: 'live', id: 'event' },
    },
  ],
};
const managed = '/v1/media/ma_' + 'a'.repeat(64) + '?candidate=im_' + 'b'.repeat(64);
const original = await sharp({ create: { width: 512, height: 288, channels: 3, background: '#faf9f6' } })
  .jpeg().toBuffer();
let withdrawn = false;
article.bodyMarkdown += '\n\nSecond paragraph.';
article.paragraphCitations = [
  { paragraph: 1, sourceIds: ['other', 'src'] },
  { paragraph: 2, sourceIds: ['src'] },
];
article.inlineMedia = [
  {
    afterParagraph: 1,
    image: {
      url: 'https://assets.example.org' + managed,
      alt: 'Inline photograph',
      caption: 'Scene at the port',
      credit: 'Desk credit',
    },
  },
];
let editionDown = false;
let incompleteEdition = false;
let emptyBriefing = false;
let articleReads = 0;
let frontpageGroups = groups;
let liveDown = false;
let liveReads = 0;
let cardReads = 0;
const backend = createServer((req, res) => {
  res.setHeader('Content-Type', 'application/json');
  if (req.url.startsWith('/v1/articles/')) articleReads++;
  if (req.url === managed) {
    if (withdrawn) {
      res.writeHead(404);
      return res.end();
    }
    res.writeHead(200, { 'Content-Type': 'image/jpeg' });
    return res.end(original);
  }
  if (req.url === '/v1/editions/current') {
    if (editionDown) {
      res.writeHead(503, { 'Retry-After': '30' });
      return res.end('{}');
    }
    const groupsBySection = Object.fromEntries(
      ['frontpage', 'world', 'india', 'politics', 'business', 'tech', 'sports', 'culture'].map((s) => [
        s,
        s === 'frontpage' ? frontpageGroups : groups,
      ]),
    );
    if (incompleteEdition) delete groupsBySection.culture;
    return res.end(JSON.stringify({ ...metadata, groupsBySection }));
  }
  if (req.url === '/v1/catch-up') {
    if (emptyBriefing) {
      res.writeHead(204);
      return res.end();
    }
    return res.end(JSON.stringify(briefing));
  }
  if (req.url === '/v1/sections/world')
    return res.end(JSON.stringify({ ...metadata, section: 'world', groups }));
  if (req.url.startsWith('/v1/article-cards?')) {
    cardReads++;
    const ids = new URL(req.url, 'http://fixture').searchParams.get('ids').split(',');
    if (ids.includes('down')) {
      res.writeHead(503);
      return res.end('{}');
    }
    return res.end(JSON.stringify(ids.map((id) => id === 'good'
      ? { id, status: 'ok', card }
      : { id, status: id === 'withdrawn' ? 'withdrawn' : 'missing' })));
  }
  if (req.url === '/v1/articles/good') return res.end(JSON.stringify(article));
  if (req.url === '/v1/articles/withdrawn') {
    res.writeHead(410);
    return res.end(
      JSON.stringify({
        withdrawal: { headline: 'Withdrawn headline', withdrawnAt: date, notice: 'Public notice' },
      }),
    );
  }
  if (req.url === '/v1/articles/down') {
    res.writeHead(503, { 'Retry-After': '30' });
    return res.end('{}');
  }
  if (req.url === '/v1/live/event') {
    liveReads++;
    if (liveDown) {
      res.writeHead(503);
      return res.end('{}');
    }
    return res.end(JSON.stringify(live));
  }
  res.writeHead(404);
  res.end('{}');
});
backend.listen(0, '127.0.0.1');
await once(backend, 'listening');
const server = spawn(
  process.execPath,
  ['node_modules/next/dist/bin/next', 'start', '-p', '43187', '-H', '127.0.0.1'],
  {
    env: {
      ...process.env,
      READER_API_URL: `http://127.0.0.1:${backend.address().port}`,
      READER_MEDIA_ORIGIN: 'https://assets.example.org',
    },
    stdio: 'ignore',
  },
);
const base = 'http://127.0.0.1:43187';
let failed = 0;
let mediaCreated = false;
async function test(name, fn) {
  try {
    await fn();
    console.log(`PASS ${name}`);
  } catch (e) {
    failed++;
    console.error(`FAIL ${name}: ${e.message}`);
  }
}
async function response(path, status, content) {
  const r = await fetch(base + path);
  assert.equal(r.status, status);
  const raw = await r.text();
  const body = raw.replace(/<script\b[^>]*>[\s\S]*?<\/script>/gi, '');
  if (content) assert.match(body, content);
  return { r, body };
}
try {
  await writeFile(`public/media/${filename}`, 'test-media', { flag: 'wx' });
  mediaCreated = true;
  for (let i = 0; i < 100; i++) {
    try {
      await fetch(base);
      break;
    } catch {
      await new Promise((r) => setTimeout(r, 100));
    }
  }
  await test('front page story and catch-up live link', async () => {
    const { body } = await response('/', 200, /Fixture story/);
    assert.match(body, /href="\/live\/event"/);
    assert.match(body, /Briefing live link/);
  });
  await test('dense edition keeps all 100 distinct stories across desks', async () => {
    const desks = ['world', 'india', 'politics', 'business', 'tech', 'sports', 'culture'];
    const stories = Array.from({ length: 100 }, (_, index) => ({
      id: 'edition-story-' + index,
      headline: 'Edition story ' + index,
      kind: 'news',
      publishedAt: date,
      sectionSlugs: [desks[index % desks.length]],
      image: index === 5 ? image : null,
    }));
    frontpageGroups = [
      { id: 'first', articles: stories.slice(0, 50) },
      { id: 'second', articles: [stories[0], ...stories.slice(50)] },
    ];
    try {
      const { body } = await response('/', 200);
      const ids = [...body.matchAll(/data-story-id="([^"]+)"/g)].map((match) => match[1]);
      assert.equal(ids[0], stories[0].id);
      assert.equal(ids.length, 100);
      assert.deepEqual(new Set(ids), new Set(stories.map((story) => story.id)));
      for (const desk of desks) assert.match(body, new RegExp('id="desk-' + desk + '"'));
    } finally {
      frontpageGroups = groups;
    }
  });
  await test('repeated placements, headlines and midnight metadata are suppressed', async () => {
    const original = { ...card, headline: 'Election results announced', publishedAt: date.slice(0, 10) + 'T00:00:00Z' };
    const alias = { ...original, id: 'repeat', headline: 'Election results announced!' };
    const duplicate = { id: 'covered', headline: 'Election results announced', summary: 'Briefing repeat',
      target: { kind: 'article', id: original.id } };
    frontpageGroups = [{ id: 'lead', articles: [original] }, { id: 'also', articles: [original, alias] }];
    briefing.items.push(duplicate);
    try {
      const { body } = await response('/', 200);
      assert.equal([...body.matchAll(/data-story-id="/g)].length, 1);
      assert.doesNotMatch(body, /00:00 UTC|<p>Briefing repeat<\/p>/);
      assert.match(body, /Briefing live link/);
    } finally {
      frontpageGroups = groups;
      briefing.items.pop();
    }
  });
  await test('edition validation requires every section and only accepts authorized media', async () => {
    incompleteEdition = true;
    try {
      await response('/', 503, /Front page unavailable/);
    } finally {
      incompleteEdition = false;
    }
    const originalImage = card.image;
    card.image = { url: 'https://untrusted.example/media/photo.jpg', alt: 'Untrusted image' };
    try {
      const { body } = await response('/', 200, /Fixture story/);
      assert.doesNotMatch(body, /untrusted\.example/);
    } finally {
      card.image = originalImage;
    }
  });
  await test('invalid IDs are rejected before reaching the reader API', async () => {
    const before = articleReads;
    await response('/article/bad.id', 404);
    await response('/api/saved?id=bad.id', 400);
    await response('/api/saved?id=' + 'a'.repeat(129), 400);
    assert.equal(articleReads, before);
  });
  await test('an empty briefing is returned as 204', async () => {
    emptyBriefing = true;
    try {
      await response('/api/catch-up', 204);
    } finally {
      emptyBriefing = false;
    }
  });
  await test('article source, body, and live link', async () => {
    const { body } = await response('/article/good', 200, /Full/);
    assert.match(body, /https:\/\/example.org\/story/);
    assert.match(body, /href="\/live\/event"/);
  });
  await test('section page story link', async () => {
    const { body } = await response('/section/world', 200, /Fixture story/);
    assert.match(body, /href="\/article\/good"/);
  });
  await test('live page and related article link', async () => {
    const { body } = await response('/live/event', 200, /Live update/);
    assert.match(body, /href="\/article\/good"/);
  });
  await test('missing articles and unknown pages provide a route back to the paper', async () => {
    for (const path of ['/article/missing', '/missing-page', '/section/missing']) {
      const { body } = await response(path, 404, /Page not found/);
      assert.match(body, /href="\/">Return to the front page/);
    }
  });
  await test('withdrawn article returns 410 and notice', () =>
    response('/article/withdrawn', 410, /Public notice/));
  await test('unavailable article returns 503 and Retry-After', async () => {
    const { r } = await response('/article/down', 503, /temporarily unavailable/i);
    assert.equal(r.headers.get('retry-after'), '30');
  });
  await test('catch-up and live APIs', async () => {
    const { r } = await response('/api/catch-up', 200, /Briefing live link/);
    assert.match(r.headers.get('cache-control'), /no-store/);
    await response('/api/live/event', 200, /Live update/);
    await response('/api/live/missing', 404);
  });
  await test('related article checks use one live read and return only available IDs', async () => {
    const previousReads = liveReads;
    const r = await fetch(base + '/api/related-articles?id=event');
    assert.equal(r.status, 200);
    assert.match(r.headers.get('cache-control'), /no-store/);
    assert.deepEqual(await r.json(), { revision: 1, ids: ['good'] });
    assert.equal(liveReads, previousReads + 1);
    live.relatedArticles = [];
    try {
      const empty = await fetch(base + '/api/related-articles?id=event');
      assert.deepEqual(await empty.json(), { revision: 1, ids: [] });
    } finally {
      live.relatedArticles = [card];
    }
    liveDown = true;
    try {
      await response('/api/related-articles?id=event', 503);
    } finally {
      liveDown = false;
    }
    await response('/api/related-articles?id=missing', 503);
  });
  await test('article media maps to mirrored local asset', async () => {
    const { body } = await response('/article/good', 200);
    assert.ok(body.includes(`src="/media/${filename}"`));
    await response(`/media/${filename}`, 200, /test-media/);
  });
  await test('front page media maps to mirrored local asset', async () => {
    const { body } = await response('/', 200);
    assert.ok(body.includes(`src="/media/${filename}"`));
  });
  await test('inline media stays paired with its paragraph and credit', async () => {
    const { body } = await response('/article/good', 200);
    assert.ok(body.indexOf('Full') < body.indexOf('Scene at the port'));
    assert.ok(body.indexOf('Scene at the port') < body.indexOf('Second paragraph'));
    assert.ok(body.includes('Desk credit') && body.includes(managed));
  });
  await test('paragraph citations link to numbered sources in first-use order', async () => {
    const { body } = await response('/article/good', 200);
    assert.match(body, /href="#article-sources-other"[^>]*>\[1\]/);
    assert.match(body, /href="#article-sources-src"[^>]*>\[2\]/);
    assert.ok(body.indexOf('id="article-sources-other"') < body.indexOf('id="article-sources-src"'));
    assert.equal((body.match(/href="#article-sources-src"/g) || []).length, 2);
  });
  await test('only bound media requests are proxied and revocations take effect immediately', async () => {
    const r = await fetch(base + managed);
    assert.equal(r.status, 200);
    assert.deepEqual(Buffer.from(await r.arrayBuffer()), original);
    assert.match(r.headers.get('cache-control'), /no-store/);
    assert.equal(r.headers.get('content-type'), 'image/jpeg');
    await response(managed + '&candidate=evil', 404);
    await response(managed + '&w=128&w=384', 404);
    await response(managed + '&w=99999', 404);
    const thumb = await fetch(base + managed + '&w=128');
    assert.equal(thumb.headers.get('content-type'), 'image/webp');
    assert.match(thumb.headers.get('cache-control'), /no-store/);
    const metadata = await sharp(await thumb.arrayBuffer()).metadata();
    assert.equal(metadata.width, 128);
    assert.equal(metadata.height, 72);
    withdrawn = true;
    await response(managed, 404);
    await response(managed + '&w=128', 404);
  });
  await test('bookmarks recheck availability and avoid returning full articles', async () => {
    const before = cardReads;
    const { r, body } = await response('/api/saved?id=good&id=withdrawn&id=missing', 200);
    assert.equal(cardReads - before, 1);
    assert.deepEqual(
      JSON.parse(body).map((x) => x.status),
      ['ok', 'withdrawn', 'missing'],
    );
    assert.match(r.headers.get('cache-control'), /no-store/);
    assert.doesNotMatch(body, /bodyMarkdown|Withdrawn headline/);
    await response('/api/saved?id=..', 400);
  });
  await test('independent catch-up remains visible during edition outage', async () => {
    editionDown = true;
    try {
      const { r, body } = await response('/', 503, /Front page unavailable/);
      assert.equal(r.headers.get('retry-after'), '30');
      assert.match(body, /Briefing live link/);
    } finally {
      editionDown = false;
    }
  });
} finally {
  server.kill();
  backend.close();
  if (mediaCreated) await unlink(`public/media/${filename}`);
}
if (failed) process.exitCode = 1;
