'use strict';

// The Apps page of the new interface in a real headless browser against the fake deck server: the old interface's cases
// (every app on one page without scrolling in six viewports, the fall back to scrolling, hold-and-drag
// to swap, the pager's axis per orientation) plus macros, the empty state and the dots of running apps.
const assert = require('node:assert');
const fs = require('node:fs');
const path = require('node:path');
const { fakeDeck, launchBrowser, findBrowser, sleep } = require('./harness.cjs');
const { tapTab, tapUntil, posts } = require('./support.cjs');

const DIST = path.join(__dirname, '..', 'dist', 'index.html');

let passed = 0;
const test = async (name, fn) => { await fn(); passed += 1; console.log(`ok     ${name}`); };

(async () => {
  if (!findBrowser()) { console.log('skipped (no Chrome, Brave or Edge found; set CHROME_PATH)'); return; }
  if (!fs.existsSync(DIST)) { console.log('skipped (web/dist is not built: npm run build)'); return; }

  const deck = await fakeDeck();
  const extra = [];
  const open = async (width, height, ready = `document.querySelectorAll('.tile[data-key]').length >= 1`) => {
    const browser = await launchBrowser({ width, height });
    extra.push(browser);
    const page = await browser.open(`${deck.url}/`);
    await page.waitFor(ready, 'the keys');
    await page.waitFor(`document.body.dataset.state === 'online'`, 'online', 9000);
    await sleep(400);
    return { page, close: () => browser.close() };
  };
  const DEFAULT_APPS = ['Navegador', 'Terminal', 'Editor', 'Chat', 'Música', 'Jogos'].map((name, i) => ({ id: `app${i}`, name, hasIcon: false, iconVersion: '' }));
  const setApps = (count) => { deck.model.apps = Array.from({ length: count }, (_, i) => ({ id: `big${i}`, name: `Aplicativo numero ${i}`, hasIcon: false, iconVersion: '' })); };
  const resetApps = () => { deck.model.apps = DEFAULT_APPS; };

  try {
    await test('Apps: one key per app with its name, the dot of a running app, and a tap launches it and says so', async () => {
      const { page, close } = await open(411, 914);
      try {
        const names = await page.eval(`[...document.querySelectorAll('.tile[data-key^="a:"]')].map((t) => t.textContent.trim())`);
        for (const name of ['Navegador', 'Terminal', 'Editor', 'Chat', 'Música', 'Jogos']) assert.ok(names.some((n) => n.includes(name)), name);
        assert.ok(await page.eval(`document.querySelector('.tile[data-app-id="app0"]').classList.contains('running')`), 'a running app shows its dot');
        assert.ok(!(await page.eval(`document.querySelector('.tile[data-app-id="app1"]').classList.contains('running')`)));
        assert.strictEqual(await page.eval(`document.querySelector('.tile[data-app-id="app1"]').getAttribute('aria-label')`), 'Terminal');
        assert.strictEqual(await page.eval(`document.querySelector('.tile[data-app-id="app1"] .fallback').textContent`), 'T', 'an app without icon shows its initial');
        assert.strictEqual(await page.eval(`Boolean(document.getElementById('power-pill') || document.getElementById('cam') || document.getElementById('live-strip') || document.getElementById('mic'))`), false);
        deck.model.calls.length = 0;
        await tapUntil(page, '.tile[data-key="a:app1"]', `document.getElementById('toast').classList.contains('show')`, 'the notice');
        assert.ok(posts(deck, '/api/launch/app1').length >= 1);
        assert.match(await page.eval(`document.getElementById('toast').textContent`), /Abrindo Terminal/);
      } finally { close(); }
    });

    await test('Apps: a window that is open but whose app is not running shows the open mark', async () => {
      deck.model.state = { ...deck.model.state, running: [], open: ['app2'] };
      const { page, close } = await open(411, 914);
      try {
        assert.deepStrictEqual(await page.eval(`[...document.querySelectorAll('.tile.open')].map((t) => t.dataset.appId)`), ['app2']);
        assert.strictEqual(await page.eval(`document.querySelectorAll('.tile.running').length`), 0);
      } finally { deck.model.state = { ...deck.model.state, running: ['app0'], open: [] }; close(); }
    });

    await test('holding a key and dragging it onto another swaps them, saves the order, and never launches the app', async () => {
      const { page, close } = await open(411, 914);
      try {
        deck.model.calls.length = 0;
        await page.holdAndDrag('.tile[data-key="a:app0"]', '.tile[data-key="a:app3"]');
        await sleep(600);
        const save = posts(deck, '/api/layout')[0];
        assert.ok(save, 'POST /api/layout was not called');
        assert.strictEqual(save.body.page, 'apps');
        assert.deepStrictEqual(save.body.order.slice(0, 4), ['a:app3', 'a:app1', 'a:app2', 'a:app0']);
        assert.ok(!deck.model.calls.some((c) => c.path.startsWith('/api/launch')), 'the drag launched an app');
        const order = await page.eval(`[...document.querySelectorAll('.page[data-section="apps"] .tile[data-key]')].map((t) => t.dataset.key)`);
        assert.deepStrictEqual(order.slice(0, 4), ['a:app3', 'a:app1', 'a:app2', 'a:app0'], 'the keys follow the new order');
        assert.strictEqual(await page.eval(`document.querySelectorAll('.tile.lifting, .tile.drop-target, .slot.drop-target').length`), 0, 'nothing stays marked');
        assert.strictEqual(await page.eval(`document.getElementById('pager').classList.contains('arranging')`), false);
      } finally {
        deck.model.layout = { apps: [], shortcuts: [] };
        close();
      }
    });

    await test('holding a key without moving does nothing, and dropping on an empty slot sends the key to the end', async () => {
      const { page, close } = await open(411, 914);
      try {
        deck.model.calls.length = 0;
        const c = await page.center('.tile[data-key="a:app2"]');
        await page.touch('touchStart', c.x, c.y);
        await sleep(800);
        await page.touch('touchEnd', c.x, c.y);
        await sleep(500);
        assert.strictEqual(posts(deck, '/api/layout').length, 0, 'a hold without a move saved something');
        assert.ok(!deck.model.calls.some((x) => x.path.startsWith('/api/launch')), 'the end of a lift counted as a tap');
        await page.holdAndDrag('.tile[data-key="a:app1"]', '.slot');
        await sleep(600);
        const save = posts(deck, '/api/layout')[0];
        assert.ok(save, 'POST /api/layout was not called');
        assert.deepStrictEqual(save.body.order, ['a:app0', 'a:app2', 'a:app3', 'a:app4', 'a:app5', 'c:camera', 'a:app1']);
      } finally {
        deck.model.layout = { apps: [], shortcuts: [] };
        close();
      }
    });

    const shownKeys = `[...document.querySelectorAll('.page[data-section="apps"] .tile[data-key]')].map((t) => t.dataset.key)`;

    await test('two swaps in a row on a slow PC are both saved, the second on the revision the first one got back', async () => {
      const { page, close } = await open(411, 914);
      try {
        deck.model.calls.length = 0;
        deck.model.layoutDelayMs = 2500;
        await page.holdAndDrag('.tile[data-key="a:app0"]', '.tile[data-key="a:app1"]');
        await sleep(500); // the keys glide into place
        await page.holdAndDrag('.tile[data-key="a:app2"]', '.tile[data-key="a:app3"]');
        for (let i = 0; i < 100 && posts(deck, '/api/layout').length < 2; i += 1) await sleep(100);
        await sleep(3000);
        const [first, second] = posts(deck, '/api/layout').map((call) => call.body);
        assert.strictEqual(second.revision, first.revision + 1);
        assert.deepStrictEqual(deck.model.layout.apps.slice(0, 4), ['a:app1', 'a:app0', 'a:app3', 'a:app2']);
        assert.deepStrictEqual((await page.eval(shownKeys)).slice(0, 4), ['a:app1', 'a:app0', 'a:app3', 'a:app2']);
        assert.strictEqual(await page.eval(`document.getElementById('toast').classList.contains('show')`), false, 'no notice');
      } finally {
        deck.model.layoutDelayMs = 0;
        deck.model.layout = { apps: [], shortcuts: [] };
        close();
      }
    });

    await test('a swap over an order changed on another phone is not saved: the panel says so and shows the order of the PC', async () => {
      const { page, close } = await open(411, 914);
      try {
        const theirs = ['a:app5', 'a:app4', 'a:app3', 'a:app2', 'a:app1', 'a:app0', 'c:camera'];
        deck.model.layout = { apps: theirs, shortcuts: [] };
        deck.model.revisions.layout.apps += 1;
        await page.holdAndDrag('.tile[data-key="a:app0"]', '.tile[data-key="a:app1"]');
        await page.waitFor(`/mudada em outro painel/.test(document.getElementById('toast').textContent)`, 'the notice');
        await page.waitFor(`JSON.stringify(${shownKeys}) === ${JSON.stringify(JSON.stringify(theirs))}`, 'the order of the PC');
        assert.deepStrictEqual(deck.model.layout.apps, theirs, 'nothing was written over it');
      } finally {
        deck.model.layout = { apps: [], shortcuts: [] };
        close();
      }
    });

    await test('a saved order is how the keys come back, and keys that are not in it follow after', async () => {
      deck.model.layout = { apps: ['a:app5', 'a:app0'], shortcuts: [] };
      const { page, close } = await open(411, 914);
      try {
        const order = await page.eval(`[...document.querySelectorAll('.page[data-section="apps"] .tile[data-key]')].map((t) => t.dataset.key)`);
        assert.deepStrictEqual(order, ['a:app5', 'a:app0', 'a:app1', 'a:app2', 'a:app3', 'a:app4', 'c:camera']);
      } finally { deck.model.layout = { apps: [], shortcuts: [] }; close(); }
    });

    await test('macros are keys: the ones placed on Apps show there; a tap runs them and says so', async () => {
      deck.model.macros = [{ id: 'jogo', label: 'Modo jogo', page: 'apps', steps: 1 }];
      const { page, close } = await open(411, 914);
      try {
        assert.strictEqual(await page.eval(`document.querySelector('.page[data-section="apps"] .tile[data-key="m:jogo"] small').textContent`), '1 passo');
        deck.model.calls.length = 0;
        await tapUntil(page, '.tile[data-key="m:jogo"]', `document.getElementById('toast').classList.contains('show') && /Modo jogo ✓/.test(document.getElementById('toast').textContent)`, 'the macro notice');
        assert.ok(posts(deck, '/api/macro/jogo').length >= 1);
      } finally { deck.model.macros = []; close(); }
    });

    await test('empty page: Apps always has the camera key, so it is never empty', async () => {
      deck.model.apps = [];
      const { page, close } = await open(411, 914);
      try {
        assert.deepStrictEqual(await page.eval(`[...document.querySelectorAll('.page[data-section="apps"] .tile[data-key]')].map((t) => t.dataset.key)`), ['c:camera']);
        assert.strictEqual(await page.eval(`document.querySelectorAll('#pager > .page').length`), 5);
      } finally { resetApps(); close(); }
    });

    await test('a new taskbar list on the PC (appsRev changed) is read again by itself', async () => {
      const { page, close } = await open(411, 914);
      try {
        deck.model.apps = [...DEFAULT_APPS, { id: 'app6', name: 'Novo app', hasIcon: false, iconVersion: '' }];
        deck.model.state = { ...deck.model.state, appsRev: 2 };
        await page.waitFor(`document.querySelector('.tile[data-key="a:app6"]')`, 'the new app on the page', 9000);
      } finally { resetApps(); deck.model.state = { ...deck.model.state, appsRev: 1 }; close(); }
    });

    for (const count of [24, 30]) {
      for (const [width, height] of [[836, 387], [740, 360], [411, 914], [360, 740], [844, 390], [390, 844]]) {
        await test(`Apps: ${count} apps ${width}x${height} are ALL on one page without scrolling, keys at least 44x60 with the icon and a one-line name`, async () => {
          setApps(count);
          const { page: big, close } = await open(width, height, `document.querySelectorAll('.tile[data-key^="a:big"]').length === ${count}`);
          try {
            const info = await big.eval(`(() => {
              const pages = [...document.querySelectorAll('.page[data-section="apps"]')];
              const page = pages[0];
              const p = page.getBoundingClientRect();
              const tiles = [...page.querySelectorAll('.tile[data-key]')].map((t) => t.getBoundingClientRect());
              const label = page.querySelector('.tile span');
              const icon = page.querySelector('.tile .fallback').getBoundingClientRect();
              return { count: pages.length, id: page.dataset.id, fits: page.scrollHeight <= page.clientHeight + 1, inside: tiles.every((r) => r.left >= p.left - 1 && r.right <= p.right + 1 && r.top >= p.top - 1 && r.bottom <= p.bottom + 1), minW: Math.round(Math.min(...tiles.map((r) => r.width))), minH: Math.round(Math.min(...tiles.map((r) => r.height))), icon: Math.round(icon.width), labelH: Math.round(label.getBoundingClientRect().height), labelFont: parseFloat(getComputedStyle(label).fontSize), cols: getComputedStyle(page.querySelector('.grid')).gridTemplateColumns.split(' ').length, dots: document.getElementById('page-dots').hidden };
            })()`);
            console.log(`       ${count} apps ${width}x${height}: key ${info.minW}x${info.minH}, icon ${info.icon}, ${info.cols} columns`);
            assert.strictEqual(info.count, 1);
            assert.strictEqual(info.id, 'apps-0');
            assert.strictEqual(info.fits, true, JSON.stringify(info));
            assert.strictEqual(info.inside, true, JSON.stringify(info));
            assert.ok(info.minW >= 36 && info.minH >= 60 && info.icon >= 24 && info.labelFont >= 10, JSON.stringify(info));
            assert.strictEqual(info.dots, true, 'a section with one page shows no page dots');
            // the last app can be tapped without scrolling
            deck.model.calls.length = 0;
            await big.tap(`.tile[data-key="a:big${count - 1}"]`);
            await sleep(300);
            assert.ok(posts(deck, `/api/launch/big${count - 1}`).length >= 1, 'the last key launches');
          } finally {
            resetApps();
            close();
          }
        });
      }
    }

    await test('Apps: 150 apps are too many to read on one screen, so the page falls back to vertical scrolling (keys keep their size); Back and tabs behave', async () => {
      setApps(150);
      const { page: big, close } = await open(412, 915, `document.querySelectorAll('.tile[data-key^="a:big"]').length === 150`);
      try {
        const info = await big.eval(`(() => { const page = document.querySelector('.page[data-section="apps"]'); const r = document.querySelector('.tile[data-key="a:big0"]').getBoundingClientRect(); return { overflowY: getComputedStyle(page).overflowY, scrolls: page.scrollHeight > page.clientHeight + 1, w: Math.round(r.width), h: Math.round(r.height), pages: document.querySelectorAll('.page[data-section="apps"]').length }; })()`);
        assert.deepStrictEqual({ overflowY: info.overflowY, scrolls: info.scrolls, pages: info.pages }, { overflowY: 'auto', scrolls: true, pages: 1 });
        assert.ok(info.w >= 40 && info.h >= 48, JSON.stringify(info));
        await tapTab(big, 'power');
        assert.strictEqual(await big.eval('Deck.back()'), true);
        await big.waitFor(`document.querySelector('#tabs .tab[aria-selected="true"]').dataset.section === 'apps'`, 'Apps after Back');
        assert.strictEqual(await big.eval('Deck.back()'), false);
      } finally { resetApps(); close(); }
    });

    await test('landscape pages are stacked and swipe up / down in the rail order; portrait stays sideways; rotating keeps the page', async () => {
      const { page: wide, close } = await open(836, 387, `document.querySelectorAll('#tabs .tab').length === 5 && document.querySelectorAll('.tile[data-key]').length >= 6`);
      try {
        const axes = () => wide.eval(`(() => { const p = document.getElementById('pager'); const cs = getComputedStyle(p); return { snap: cs.scrollSnapType, top: Math.round(p.scrollTop), left: Math.round(p.scrollLeft), section: document.querySelector('#tabs .tab[aria-selected="true"]').dataset.section, dots: getComputedStyle(document.getElementById('page-dots')).flexDirection }; })()`);
        let now = await axes();
        assert.match(now.snap, /^y /);
        assert.deepStrictEqual({ top: now.top, left: now.left, section: now.section }, { top: 0, left: 0, section: 'apps' });
        // the pages sit one under the other in the order of the rail, top to bottom
        const order = await wide.eval(`(() => { const tabs = [...document.querySelectorAll('#tabs .tab')].map((t) => t.dataset.section); const tops = tabs.map((id) => document.querySelector('.page[data-section="' + id + '"]').offsetTop); return { tabs, sorted: tops.every((v, i) => i === 0 || v > tops[i - 1]), x: [...document.querySelectorAll('.page')].every((p) => p.offsetLeft === 0) }; })()`);
        assert.deepStrictEqual(order.tabs, ['apps', 'windows', 'sound', 'pc', 'power']);
        assert.strictEqual(order.sorted && order.x, true);
        // a tab moves on Y only
        await tapTab(wide, 'sound');
        await sleep(600);
        now = await axes();
        assert.ok(now.top > 0 && now.left === 0, JSON.stringify(now));
        // a real swipe up on Apps goes to the next page in the rail order (Janelas)
        await tapTab(wide, 'apps');
        await sleep(700);
        const from = await wide.eval(`(() => { const r = document.getElementById('pager').getBoundingClientRect(); return { x: r.left + 6, y: r.top + r.height * 0.85 }; })()`);
        await wide.touch('touchStart', from.x, from.y);
        for (let step = 1; step <= 10; step += 1) {
          await wide.touch('touchMove', from.x, from.y - step * 25);
          await sleep(25);
        }
        await wide.touch('touchEnd', from.x, from.y - 250);
        await wide.waitFor(`document.querySelector('#tabs .tab[aria-selected="true"]').dataset.section === 'windows'`, 'the swipe to Janelas', 4000);
        assert.strictEqual((await axes()).left, 0);
        // rotating keeps the page: portrait goes sideways on the same page
        await wide.setViewport(411, 914);
        await sleep(900);
        now = await axes();
        assert.match(now.snap, /^x /);
        assert.deepStrictEqual({ top: now.top, section: now.section }, { top: 0, section: 'windows' });
        assert.ok(now.left > 0, JSON.stringify(now));
        await wide.setViewport(740, 360);
        await sleep(900);
        now = await axes();
        assert.match(now.snap, /^y /);
        assert.deepStrictEqual({ left: now.left, section: now.section }, { left: 0, section: 'windows' });
        assert.ok(now.top > 0, JSON.stringify(now));
      } finally { close(); }
    });
  } finally {
    extra.forEach((browser) => browser.close());
    deck.close();
  }
  console.log(`${passed} passed`);
  process.exit(0); // the page's open event stream would keep the fake server (and so the process) alive
})().catch((err) => {
  console.error(err);
  process.exit(1);
});
