'use strict';

// The tabs the PC chose (`sections` of the layout): which show and in what order, where the panel opens, what a hidden tab no longer does,
// and the bar with one, two and five of them. A real headless browser against the fake deck server.
const assert = require('node:assert');
const fs = require('node:fs');
const path = require('node:path');
const { fakeDeck, launchBrowser, findBrowser, sleep } = require('./harness.cjs');
const { tapTab, tapUntil } = require('./support.cjs');

const DIST = path.join(__dirname, '..', 'dist', 'index.html');
const ALL = ['apps', 'windows', 'sound', 'pc', 'power'];
const TABS = `[...document.querySelectorAll('#tabs .tab')].map((t) => t.dataset.section)`;
const PAGES = `[...document.querySelectorAll('#pager > .page')].map((p) => p.dataset.section)`;
const SELECTED = `document.querySelector('#tabs .tab[aria-selected="true"]')?.dataset.section`;
// the page that fills the screen
const ON_SCREEN = `(() => { const box = document.getElementById('pager').getBoundingClientRect(); const x = box.left + box.width / 2; const y = box.top + box.height / 2; return [...document.querySelectorAll('#pager > .page')].find((p) => { const r = p.getBoundingClientRect(); return r.left <= x && x < r.right && r.top <= y && y < r.bottom; })?.dataset.section; })()`;
// what the pages of each tab ask of the PC
const ASKS = {
  windows: (call) => /^\/api\/(windows|screens)/.test(call.path) || /(^|,)windows(,|$)/.test(call.topics || ''),
  sound: (call) => /^\/api\/(audio|media)/.test(call.path) || /(^|,)(audio|media)(,|$)/.test(call.topics || ''),
  pc: (call) => /^\/api\/monitor\/(sample|processes|info)/.test(call.path) || /(^|,)(monitor|processes)(,|$)/.test(call.topics || ''),
  power: (call) => call.path === '/api/power' || /(^|,)power(,|$)/.test(call.topics || ''),
};

let passed = 0;
const test = async (name, fn) => { await fn(); passed += 1; console.log(`ok     ${name}`); };

(async () => {
  if (!findBrowser()) { console.log('skipped (no Chrome, Brave or Edge found; set CHROME_PATH)'); return; }
  if (!fs.existsSync(DIST)) { console.log('skipped (web/dist is not built: npm run build)'); return; }

  const deck = await fakeDeck();
  const browsers = [];
  const open = async (width, height) => {
    const browser = await launchBrowser({ width, height });
    browsers.push(browser);
    const page = await browser.open(`${deck.url}/`);
    await page.waitFor(`document.querySelectorAll('.tile[data-key]').length >= 6`, 'the keys');
    await page.waitFor(`document.body.dataset.state === 'online'`, 'online', 9000);
    await sleep(400);
    return { page, close: () => browser.close() };
  };
  /** the manager saves another list: the PC asks the open panels to read the layout again */
  const choose = async (page, sections) => {
    deck.model.sections = sections;
    deck.model.pushPanel('refresh');
    const from = Date.now();
    await page.waitFor(`JSON.stringify(${TABS}) === ${JSON.stringify(JSON.stringify(sections))} && JSON.stringify(${PAGES}) === ${JSON.stringify(JSON.stringify(sections))}`, `the tabs ${sections}`, 2000);
    return Date.now() - from;
  };
  const rest = async (page, section) => {
    await page.waitFor(`${SELECTED} === '${section}' && ${ON_SCREEN} === '${section}'`, `resting on ${section}`, 6000);
    await sleep(300);
    assert.strictEqual(await page.eval(SELECTED), section);
    assert.strictEqual(await page.eval(ON_SCREEN), section);
  };

  try {
    for (const [width, height, orientation] of [[915, 412, 'landscape'], [412, 915, 'portrait']]) {
      await test(`${orientation}: only the chosen tabs show, in their order, the panel opens on the first and follows a change within 2 s`, async () => {
        deck.model.sections = ['sound', 'apps', 'power'];
        const { page, close } = await open(width, height);
        try {
          assert.deepStrictEqual(await page.eval(TABS), ['sound', 'apps', 'power']);
          assert.deepStrictEqual(await page.eval(PAGES), ['sound', 'apps', 'power']);
          await rest(page, 'sound');
          for (const section of ['apps', 'power', 'sound']) {
            await tapTab(page, section);
            await rest(page, section);
          }
          // the pages sit in the order of the tabs, along the axis a swipe moves
          const places = await page.eval(`[...document.querySelectorAll('#pager > .page')].map((p) => { const r = p.getBoundingClientRect(); return ${orientation === 'landscape'} ? r.top : r.left; })`);
          assert.ok(places[0] < places[1] && places[1] < places[2], JSON.stringify(places));
          // the tab on screen stays when others move around it
          await tapTab(page, 'apps');
          await rest(page, 'apps');
          const took = await choose(page, ['power', 'windows', 'apps']);
          assert.ok(took <= 2000, `${took} ms`);
          await rest(page, 'apps');
          // and when it is hidden, the first one
          await choose(page, ['sound', 'power', 'apps']);
          await tapTab(page, 'power');
          await rest(page, 'power');
          await choose(page, ['sound', 'apps']);
          await rest(page, 'sound');
          assert.deepStrictEqual(page.errors, []);
        } finally { deck.model.sections = ALL; close(); }
      });
    }

    await test('a swipe goes to the neighbour of the chosen order', async () => {
      deck.model.sections = ['windows', 'apps'];
      const { page, close } = await open(915, 412);
      try {
        await rest(page, 'windows');
        const box = await page.eval(`(() => { const r = document.getElementById('pager').getBoundingClientRect(); return { left: r.left, top: r.top, height: r.height }; })()`);
        await page.touch('touchStart', box.left + 6, box.top + box.height * 0.85);
        for (let step = 1; step <= 10; step += 1) { await page.touch('touchMove', box.left + 6, box.top + box.height * (0.85 - 0.065 * step)); await sleep(25); }
        await page.touch('touchEnd', box.left + 6, box.top + box.height * 0.2);
        await rest(page, 'apps');
      } finally { deck.model.sections = ALL; close(); }
    });

    await test('a hidden tab asks the PC for nothing and listens to none of its live topics', async () => {
      deck.model.sections = ['apps', 'sound'];
      deck.model.calls.length = 0;
      const { page, close } = await open(915, 412);
      try {
        for (const section of ['sound', 'apps', 'sound']) { await tapTab(page, section); await rest(page, section); }
        await sleep(2500);
        assert.ok(deck.model.calls.some(ASKS.sound), 'the tab that shows does ask');
        for (const hidden of ['windows', 'pc', 'power']) {
          assert.deepStrictEqual(deck.model.calls.filter(ASKS[hidden]), [], hidden);
        }
      } finally { deck.model.sections = ALL; close(); }
    });

    await test('a webhook, a rule or a game that point at a hidden tab do nothing, and the frame counter keeps showing', async () => {
      deck.model.sections = ['apps', 'sound'];
      const { page, close } = await open(915, 412);
      try {
        await tapTab(page, 'sound');
        await rest(page, 'sound');
        deck.model.pushPanel('goto', { page: 'power' });
        deck.model.pushPanel('goto', { page: 'pc', rule: 'jogo' });
        await sleep(900);
        await rest(page, 'sound');
        await tapTab(page, 'apps');
        await rest(page, 'apps');
        // the rule that never moved the page has nowhere to take it back from
        deck.model.pushPanel('back', { rule: 'jogo' });
        await sleep(900);
        await rest(page, 'apps');
        deck.model.fps = { fps: 90, frameMs: 11.1, app: 'Jogo', source: 'RTSS' };
        deck.model.pushGame();
        await page.waitFor(`!document.getElementById('fps').hidden && document.querySelector('#fps b').textContent === '90'`, 'the counter', 8000);
        await rest(page, 'apps');
        // the PC tab coming back in the middle of the game does not pull the page there
        await choose(page, ['apps', 'sound', 'pc']);
        await sleep(900);
        await rest(page, 'apps');
        assert.deepStrictEqual(page.errors, []);
      } finally { deck.model.fps = null; deck.model.sections = ALL; close(); }
    });

    await test('"Editar botões" and Back work with Apps in any place', async () => {
      deck.model.sections = ['power', 'sound', 'apps'];
      const { page, close } = await open(411, 914);
      try {
        await rest(page, 'power');
        await tapUntil(page, '#menu', `!document.getElementById('menu-pop').hidden`, 'the menu');
        await sleep(300);
        await page.eval(`[...document.querySelectorAll('#menu-pop button')].find((b) => b.textContent.trim() === 'Editar botões').click()`);
        await page.waitFor(`document.body.classList.contains('editing')`, 'edit mode');
        await rest(page, 'apps');
        assert.strictEqual(await page.eval('Deck.back()'), true);
        await page.waitFor(`!document.body.classList.contains('editing')`, 'the mode ended');
        await tapTab(page, 'power');
        await rest(page, 'power');
        assert.strictEqual(await page.eval('Deck.back()'), true, 'Back goes to Apps');
        await rest(page, 'apps');
        assert.strictEqual(await page.eval('Deck.back()'), false);
      } finally { deck.model.sections = ALL; close(); }
    });

    for (const sections of [['apps'], ['apps', 'power'], ALL]) {
      await test(`the bar with ${sections.length} tab(s) stays aligned in landscape and in portrait`, async () => {
        deck.model.sections = sections;
        const { page, close } = await open(915, 412);
        try {
          for (const [width, height, orientation] of [[915, 412, 'landscape'], [412, 915, 'portrait']]) {
            await page.setViewport(width, height);
            await sleep(700);
            const bar = await page.eval(`(() => {
              const rect = (e) => { const r = e.getBoundingClientRect(); return { l: r.left, t: r.top, r: r.right, b: r.bottom, w: r.width, h: r.height }; };
              return { nav: rect(document.querySelector('nav.nav')), gear: rect(document.getElementById('menu')), tabs: [...document.querySelectorAll('#tabs .tab')].map(rect), screen: { w: innerWidth, h: innerHeight } };
            })()`);
            const message = `${orientation}: ${JSON.stringify(bar)}`;
            assert.strictEqual(bar.tabs.length, sections.length, message);
            for (const tab of bar.tabs) {
              assert.ok(tab.w >= 44 && tab.h >= 40, message);
              assert.ok(tab.l >= -0.5 && tab.r <= bar.screen.w + 0.5 && tab.t >= -0.5 && tab.b <= bar.screen.h + 0.5, message);
              assert.ok(!(bar.gear.l < tab.r - 0.5 && bar.gear.r > tab.l + 0.5 && bar.gear.t < tab.b - 0.5 && bar.gear.b > tab.t + 0.5), `the gear covers a tab, ${message}`);
            }
            // one column in landscape, one row in portrait, all the same size
            const same = (key) => bar.tabs.every((tab) => Math.abs(tab[key] - bar.tabs[0][key]) <= 1);
            assert.ok(orientation === 'landscape' ? same('l') && same('w') && same('h') : same('t') && same('w') && same('h'), message);
            await rest(page, 'apps');
          }
          assert.deepStrictEqual(page.errors, []);
        } finally { deck.model.sections = ALL; close(); }
      });
    }
  } finally {
    browsers.forEach((browser) => browser.close());
    deck.close();
  }
  console.log(`${passed} passed`);
  process.exit(0); // the page's open event stream would keep the fake server (and so the process) alive
})().catch((err) => {
  console.error(err);
  process.exit(1);
});
