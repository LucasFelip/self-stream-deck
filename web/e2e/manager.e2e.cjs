'use strict';

// The manager's apps screen, as the window of the PC shows it: a key is handed over, the window's file chooser is played by a stand-in
// (`window.ipc`) and by the event it answers with. A real headless browser against the fake deck server.
const assert = require('node:assert');
const fs = require('node:fs');
const path = require('node:path');
const { fakeDeck, launchBrowser, findBrowser, sleep } = require('./harness.cjs');
const { posts } = require('./support.cjs');

const DIST = path.join(__dirname, '..', 'dist', 'index.html');
// what the window does: it remembers what the page asked of it
const WINDOW = `window.__asked = []; window.ipc = { postMessage: (message) => window.__asked.push(message) };`;

let passed = 0;
const test = async (name, fn) => { await fn(); passed += 1; console.log(`ok     ${name}`); };

(async () => {
  if (!findBrowser()) { console.log('skipped (no Chrome, Brave or Edge found; set CHROME_PATH)'); return; }
  if (!fs.existsSync(DIST)) { console.log('skipped (web/dist is not built: npm run build)'); return; }

  const deck = await fakeDeck();
  const browsers = [];
  const DEFAULT_APPS = deck.model.apps;
  const reset = () => {
    Object.assign(deck.model, { apps: DEFAULT_APPS, hidden: [], refuse: {}, inUse: {}, managerFails: 0, uploads: {}, managerKey: 'chave-de-teste-do-gerenciador', refuseTabs: null, sections: ['apps', 'windows', 'sound', 'pc', 'power'] });
    deck.model.calls.length = 0;
  };

  /** the window of the PC: 1280×720, with the key handed over */
  const open = async ({ width = 1280, height = 720, key = true, keys = 6 } = {}) => {
    const browser = await launchBrowser({ width, height });
    browsers.push(browser);
    const page = await browser.open(`${deck.url}/`, { script: WINDOW });
    await page.waitFor(`document.querySelectorAll('.tile[data-key]').length >= ${keys}`, 'the keys');
    await page.waitFor(`document.body.dataset.state === 'online'`, 'online', 9000);
    const hand = (value = deck.model.managerKey) => page.eval(`(() => { window.__ssdManagerKey = ${JSON.stringify(value)}; window.dispatchEvent(new Event('ssd-manager-key')); })()`);
    if (key) await hand();
    await sleep(400);

    const click = async (selector) => {
      await page.waitFor(`document.querySelector(${JSON.stringify(selector)}) && !document.querySelector(${JSON.stringify(selector)}).disabled`, selector);
      await page.eval(`document.querySelector(${JSON.stringify(selector)}).click()`);
    };
    const value = (selector) => page.eval(`document.querySelector(${JSON.stringify(selector)})?.value`);
    const typeInto = (selector, text) => page.eval(`(() => {
      const el = document.querySelector(${JSON.stringify(selector)});
      Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, 'value').set.call(el, ${JSON.stringify(text)});
      el.dispatchEvent(new Event('input', { bubbles: true }));
    })()`);
    const screen = async () => {
      await click('#manager-status');
      await click('.mg-screens [data-screen="apps"]');
      await page.waitFor(`document.querySelectorAll('.mg-row').length >= 6 && !document.querySelector('.mg-apps').closest('.overlay').hidden`, 'the apps screen', 8000);
    };
    const isOpen = () => page.eval(`Boolean(document.querySelector('.mg-apps')) && !document.querySelector('.mg-apps').closest('.overlay').hidden`);
    const rows = () => page.eval(`[...document.querySelectorAll('.mg-row')].map((r) => ({ id: r.dataset.appId, name: r.querySelector('.ed-main b').textContent, tags: r.querySelector('.ed-main small').textContent, on: r.getAttribute('aria-pressed') === 'true' }))`);
    const files = (paths) => page.eval(`window.dispatchEvent(new CustomEvent('ssd-manager-files', { detail: ${JSON.stringify(paths)} }))`);
    const select = (id) => click(`.mg-row[data-app-id="${id}"]`);
    const sheet = () => page.eval(`document.querySelector('#modal-root .sheet')?.innerText.replace(/\\s+/g, ' ') ?? null`);
    const noSheet = () => page.waitFor(`!document.querySelector('#modal-root .sheet')`, 'the question gone');
    const toast = (text) => page.waitFor(`document.getElementById('toast').classList.contains('show') && document.getElementById('toast').textContent === ${JSON.stringify(text)}`, `the notice "${text}"`);
    /** gives the file input a picture drawn here (or the bytes given), as the Windows chooser would */
    const pickPicture = (name, type, drawing) => page.eval(`(async () => {
      let blob;
      if (${JSON.stringify(drawing.bytes ?? null)}) blob = new Blob([new Uint8Array(${JSON.stringify(drawing.bytes ?? [])})], { type: ${JSON.stringify(type)} });
      else {
        const canvas = document.createElement('canvas');
        canvas.width = ${drawing.width ?? 1}; canvas.height = ${drawing.height ?? 1};
        const context = canvas.getContext('2d');
        context.fillStyle = '#ff0000';
        context.fillRect(0, 0, canvas.width, canvas.height);
        blob = await new Promise((resolve) => canvas.toBlob(resolve, ${JSON.stringify(type)}));
        if (blob.type !== ${JSON.stringify(type)}) throw new Error('the browser cannot make ' + ${JSON.stringify(type)});
      }
      const transfer = new DataTransfer();
      transfer.items.add(new File([blob], ${JSON.stringify(name)}, { type: ${JSON.stringify(type)} }));
      const input = document.getElementById('mg-file');
      input.files = transfer.files;
      input.dispatchEvent(new Event('change', { bubbles: true }));
    })()`);
    return { page, close: () => browser.close(), hand, click, value, typeInto, screen, isOpen, rows, files, select, sheet, noSheet, toast, pickPicture };
  };
  /** the size of a PNG, and the colour and opacity of some of its points */
  const look = (page, bytes, points) => page.eval(`(async () => {
    const image = await createImageBitmap(new Blob([new Uint8Array(${JSON.stringify([...bytes])})], { type: 'image/png' }));
    const canvas = document.createElement('canvas');
    canvas.width = image.width; canvas.height = image.height;
    const context = canvas.getContext('2d');
    context.drawImage(image, 0, 0);
    return { width: image.width, height: image.height, points: ${JSON.stringify(points)}.map(([x, y]) => [...context.getImageData(x, y, 1, 1).data]) };
  })()`);

  try {
    await test('in a phone or a browser there is no way into the manager; in the window the badge and the menu open it', async () => {
      reset();
      const w = await open({ key: false });
      try {
        assert.strictEqual(await w.page.eval(`Boolean(document.querySelector('.mg-apps, #manager-status'))`), false);
        assert.ok(!(await w.page.eval(`document.getElementById('menu-pop').textContent`)).includes('Apps do PC'));
        await w.files(['C:\\x\\a.exe']);
        await sleep(400);
        assert.strictEqual(deck.model.calls.some((call) => call.path.startsWith('/api/manager')), false, 'nothing is asked without a key');
        await w.hand();
        await w.page.waitFor(`document.getElementById('manager-status')`, 'the badge');
        await w.click('#menu');
        await w.page.eval(`[...document.querySelectorAll('#menu-pop button')].find((b) => b.textContent.trim() === 'Apps do PC').click()`);
        await w.page.waitFor(`document.querySelectorAll('.mg-key[data-preview-key^="a:"]').length === 6`, 'the screen from the menu');
        assert.strictEqual(await w.page.eval('Deck.back()'), true);
        assert.strictEqual(await w.isOpen(), false);
        await w.screen();
        assert.deepStrictEqual(w.page.errors, []);
      } finally { w.close(); }
    });

    await test('T08.1 "Adicionar app" asks the window for the Windows chooser; what is chosen becomes a key, and giving up changes nothing', async () => {
      reset();
      const w = await open();
      try {
        await w.screen();
        await w.click('#mg-add');
        assert.deepStrictEqual(await w.page.eval('window.__asked'), ['pick-programs']);
        // giving up: the window says nothing, or sends an empty list
        await w.files([]);
        await sleep(400);
        assert.strictEqual(posts(deck, '/api/manager/apps').length, 0);
        await w.files(['C:\\Jogos\\Meu Jogo.exe']);
        await w.toast('App adicionado');
        await w.page.waitFor(`document.querySelectorAll('.mg-row').length === 7`, 'the new row');
        const added = (await w.rows()).at(-1);
        assert.deepStrictEqual([added.name, added.tags, added.on], ['Meu Jogo', 'adicionado', true]);
        assert.strictEqual(await w.value('#mg-name'), 'Meu Jogo');
        // and the deck behind has the key
        await w.page.waitFor(`document.querySelector('.tile[data-key="a:${added.id}"]')`, 'the key');
      } finally { w.close(); }
    });

    await test('T08.2 files dragged into the window open the screen; the good ones are added and the refused ones explained', async () => {
      reset();
      deck.model.refuse = { '\\\\servidor\\x.exe': 'network', 'C:\\a\\nota.txt': 'extension', 'C:\\a\\Um.exe': 'duplicate' };
      const w = await open();
      try {
        assert.strictEqual(await w.isOpen(), false);
        await w.files(['C:\\a\\Dois.lnk', '\\\\servidor\\x.exe', 'C:\\a\\nota.txt', 'C:\\a\\Tres.exe', 'C:\\a\\Um.exe']);
        await w.toast('2 apps adicionados');
        assert.strictEqual(await w.isOpen(), true);
        const text = await w.sheet();
        assert.match(text, /3 arquivos não foram adicionados/);
        assert.match(text, /x\.exe: arquivos da rede não podem ser adicionados/);
        assert.match(text, /nota\.txt: só é possível adicionar programas \(\.exe\) e atalhos \(\.lnk\)/);
        assert.match(text, /Um\.exe: este programa já está no painel/);
        await w.click('.mg-cancel');
        await w.noSheet();
        assert.deepStrictEqual((await w.rows()).slice(-2).map((row) => row.name), ['Dois', 'Tres']);
        assert.deepStrictEqual(w.page.errors.filter((error) => !/40[09]/.test(error)), []);
      } finally { w.close(); }
    });

    await test('T08.3 name, arguments and folder are saved together, and leaving with changes asks first', async () => {
      reset();
      const w = await open();
      try {
        await w.screen();
        await w.files(['C:\\a\\Ferramenta.exe']);
        await w.toast('App adicionado');
        const id = (await w.rows()).at(-1).id;
        await w.typeInto('#mg-name', 'Minha ferramenta');
        await w.typeInto('#mg-args', '--modo rapido');
        await w.typeInto('#mg-cwd', 'C:\\a');
        // another app: asks; "Continuar editando" keeps it all
        await w.select('app1');
        assert.match(await w.sheet(), /Descartar alterações\?/);
        await w.click('.mg-cancel');
        await w.noSheet();
        assert.deepStrictEqual([await w.value('#mg-name'), await w.value('#mg-args'), await w.value('#mg-cwd')], ['Minha ferramenta', '--modo rapido', 'C:\\a']);
        // closing asks too
        await w.click('.mg-apps ~ *, .overlay:not([hidden]) .overlay-close');
        assert.match(await w.sheet(), /Descartar alterações\?/);
        await w.click('.mg-cancel');
        await w.noSheet();
        assert.strictEqual(await w.isOpen(), true);
        assert.strictEqual(posts(deck, `/api/manager/apps/${id}`).length, 0, 'nothing saved yet');
        await w.click('#mg-save');
        await w.toast('Salvo');
        assert.deepStrictEqual(posts(deck, `/api/manager/apps/${id}`)[0].body, { args: '--modo rapido', cwd: 'C:\\a' });
        assert.deepStrictEqual(posts(deck, `/api/manager/apps/${id}/name`)[0].body, { name: 'Minha ferramenta' });
        await w.page.waitFor(`document.querySelector('.tile[data-key="a:${id}"]').getAttribute('aria-label') === 'Minha ferramenta'`, 'the new name on the deck');
        // discard drops it
        await w.typeInto('#mg-name', 'Outro');
        await w.select('app1');
        await w.click('.mg-confirm');
        await w.noSheet();
        assert.strictEqual(await w.value('#mg-name'), 'Terminal');
        await w.select(id);
        assert.strictEqual(await w.value('#mg-name'), 'Minha ferramenta');
        // and the original name comes back with one button
        await w.click('#mg-original-name');
        await w.click('#mg-save');
        await w.toast('Salvo');
        assert.ok(deck.model.calls.some((call) => call.method === 'DELETE' && call.path === `/api/manager/apps/${id}/name`));
      } finally { w.close(); }
    });

    await test('T08.4 a PNG, JPG, WebP or ICO is previewed and sent as a square PNG, whole and not stretched; a broken one is explained', async () => {
      reset();
      const w = await open();
      try {
        await w.screen();
        await w.select('app1');
        for (const [name, type, width, height, side, filled] of [
          ['foto.jpg', 'image/jpeg', 900, 300, 256, [256, 85]],
          ['foto.webp', 'image/webp', 100, 400, 256, [64, 256]],
          ['pequena.png', 'image/png', 40, 20, 40, [40, 20]],
        ]) {
          delete deck.model.uploads.app1;
          await w.pickPicture(name, type, { width, height });
          await w.page.waitFor(`document.querySelector('.mg-picture img')?.src.startsWith('blob:') && document.querySelector('.mg-picture img').naturalWidth === ${side}`, `the preview of ${name}`);
          assert.strictEqual(Object.keys(deck.model.uploads).length, 0, 'sent only on save');
          await w.click('#mg-save');
          await w.toast('Salvo');
          const sent = deck.model.uploads.app1;
          assert.deepStrictEqual([...sent.subarray(0, 4)], [0x89, 0x50, 0x4e, 0x47], name);
          // the picture is a band across the middle: opaque inside it, clear outside it
          const [w_, h_] = filled;
          const middle = [Math.floor(side / 2), Math.floor(side / 2)];
          const edge = w_ > h_ ? [Math.floor(side / 2), 1] : [1, Math.floor(side / 2)];
          const inside = w_ > h_ ? [1, Math.floor(side / 2)] : [Math.floor(side / 2), 1];
          const seen = await look(w.page, sent, [middle, edge, inside]);
          assert.deepStrictEqual([seen.width, seen.height], [side, side], name);
          assert.ok(seen.points[0][3] === 255 && seen.points[0][0] > 200, `${name}: the middle ${seen.points[0]}`);
          assert.strictEqual(seen.points[1][3], 0, `${name}: the margin is not clear ${seen.points[1]}`);
          assert.strictEqual(seen.points[2][3], 255, `${name}: the picture does not reach its long side ${seen.points[2]}`);
        }
        // an ICO: its one picture inside is a PNG
        const png = [...deck.model.uploads.app1];
        const size = [png.length & 255, (png.length >> 8) & 255, (png.length >> 16) & 255, 0];
        const ico = [0, 0, 1, 0, 1, 0, 40, 40, 0, 0, 1, 0, 32, 0, ...size, 22, 0, 0, 0, ...png];
        delete deck.model.uploads.app1;
        await w.pickPicture('icone.ico', 'image/x-icon', { bytes: ico });
        await w.page.waitFor(`document.querySelector('.mg-picture img')?.src.startsWith('blob:')`, 'the preview of the ICO');
        await w.click('#mg-save');
        await w.toast('Salvo');
        assert.strictEqual((await look(w.page, deck.model.uploads.app1, [[20, 20]])).width, 40);
        // refused with words, and nothing to save
        for (const [name, type, bytes, words] of [
          ['quebrada.png', 'image/png', [1, 2, 3, 4, 5], /Não foi possível ler esta imagem/],
          ['animada.gif', 'image/gif', [71, 73, 70, 56, 57, 97], /PNG, JPG, WebP ou ICO/],
          ['disfarce.png', 'image/png', [...Buffer.from('<svg xmlns="http://www.w3.org/2000/svg"/>')], /Não foi possível ler esta imagem/],
        ]) {
          await w.pickPicture(name, type, { bytes });
          await w.page.waitFor(`${words}.test(document.getElementById('mg-problem')?.textContent ?? '')`, `the words for ${name}`);
          assert.strictEqual(await w.page.eval(`document.getElementById('mg-save').disabled`), true);
        }
        // taking the picture away
        await w.click('#mg-original-picture');
        await w.click('#mg-save');
        await w.toast('Salvo');
        assert.strictEqual(deck.model.uploads.app1, undefined);
        assert.deepStrictEqual(w.page.errors, []);
      } finally { w.close(); }
    });

    await test('T08.5 and T08.6 removing asks first and says which macros hold the app; a pinned app is only hidden; a missing file is marked', async () => {
      reset();
      deck.model.apps = [...DEFAULT_APPS, { id: 'x000000000099', name: 'Sumido', originalName: 'Sumido', hasIcon: false, iconVersion: '', custom: true, missing: true, path: 'C:\\s.exe', args: '', cwd: '' }];
      deck.model.inUse = { x000000000099: ['Modo jogo', 'Trabalho'] };
      const w = await open();
      try {
        await w.screen();
        assert.strictEqual((await w.rows()).at(-1).tags, 'adicionado · arquivo não encontrado');
        await w.select('app2');
        assert.strictEqual(await w.page.eval(`Boolean(document.querySelector('#mg-remove, #mg-args'))`), false, 'a pinned app has nothing to remove');
        await w.click('#mg-hide');
        await w.toast('O botão saiu do celular');
        assert.deepStrictEqual(posts(deck, '/api/editor/apps').at(-1).body.hidden, ['app2']);
        await w.page.waitFor(`document.getElementById('mg-hide').textContent === 'Mostrar no celular' && !document.querySelector('.tile[data-key="a:app2"]')`, 'hidden');
        await w.click('#mg-hide');
        await w.toast('O botão voltou ao celular');
        await w.select('x000000000099');
        assert.match(await w.page.eval(`document.querySelector('.mg-form').textContent`), /não está mais no PC/);
        await w.click('#mg-remove');
        assert.match(await w.sheet(), /Remover Sumido\?.*O programa continua instalado/);
        await w.click('.mg-cancel');
        await w.noSheet();
        assert.strictEqual(deck.model.calls.some((call) => call.method === 'DELETE'), false);
        await w.click('#mg-remove');
        await w.click('.mg-confirm');
        await w.page.waitFor(`document.querySelector('#modal-root .sheet')?.textContent.includes('usado em macros')`, 'the macros');
        assert.match(await w.sheet(), /Modo jogo.*Trabalho/);
        await w.click('.mg-cancel');
        await w.noSheet();
        assert.strictEqual((await w.rows()).length, 7);
        deck.model.inUse = {};
        await w.click('#mg-remove');
        await w.click('.mg-confirm');
        await w.toast('App removido');
        await w.page.waitFor(`document.querySelectorAll('.mg-row').length === 6`, 'the row gone');
        assert.deepStrictEqual(w.page.errors.filter((error) => !/409/.test(error)), []);
      } finally { w.close(); }
    });

    await test('T08.7 a refusal, a PC error, a lost connection or a restarted program do not lose what was typed', async () => {
      reset();
      const w = await open();
      try {
        await w.screen();
        await w.files(['C:\\a\\App.exe']);
        await w.toast('App adicionado');
        const typed = async () => [await w.value('#mg-name'), await w.value('#mg-args'), await w.value('#mg-cwd')];
        await w.typeInto('#mg-name', 'Nome novo');
        await w.typeInto('#mg-args', '-a');
        await w.typeInto('#mg-cwd', 'pasta-que-nao-existe');
        const mine = ['Nome novo', '-a', 'pasta-que-nao-existe'];
        const failsWith = async (words) => {
          await w.click('#mg-save');
          await w.page.waitFor(`${words}.test(document.getElementById('mg-problem')?.textContent ?? '')`, `${words}`, 8000);
          assert.deepStrictEqual(await typed(), mine);
        };
        await failsWith(/pasta inicial precisa ser uma pasta/);
        await w.typeInto('#mg-cwd', 'C:\\a');
        mine[2] = 'C:\\a';
        deck.model.managerFails = 500;
        await failsWith(/o disco do PC falhou/);
        deck.model.managerFails = 0;
        // the program restarted: the old key is refused until the window hands over the new one
        deck.model.managerKey = 'chave-nova';
        await failsWith(/não aceitou a permissão/);
        // the PC gone, and the lists reading again meanwhile
        deck.model.down = true;
        await sleep(2500);
        assert.deepStrictEqual(await typed(), mine);
        deck.model.down = false;
        await w.hand();
        await sleep(600);
        assert.deepStrictEqual(await typed(), mine);
        await w.click('#mg-save');
        await w.toast('Salvo');
        assert.strictEqual(deck.model.apps.at(-1).name, 'Nome novo');
      } finally { w.close(); }
    });

    await test('T08.8 everything works with the keyboard alone', async () => {
      reset();
      const w = await open();
      const { page } = w;
      /** tabs until the focus is on the element */
      const tabTo = async (selector) => {
        for (let i = 0; i < 80; i += 1) {
          if (await page.eval(`document.activeElement?.matches(${JSON.stringify(selector)})`)) return;
          await page.key('Tab');
        }
        throw new Error(`the keyboard never reaches ${selector}: ${await page.eval('document.activeElement?.outerHTML.slice(0, 120)')}`);
      };
      const press = async (selector, key = 'Enter') => { await tabTo(selector); await page.key(key); };
      try {
        await press('#manager-status');
        await press('.mg-screens [data-screen="apps"]');
        await tabTo('#mg-add');
        await page.key('Enter');
        assert.deepStrictEqual(await page.eval('window.__asked'), ['pick-programs']);
        await w.files(['C:\\a\\Teclado.exe']);
        await w.toast('App adicionado');
        await press('.mg-row[data-app-id="app1"]');
        await press('.mg-row[aria-pressed="false"][data-app-id^="x"]', 'Space');
        await tabTo('#mg-name');
        await page.eval(`document.getElementById('mg-name').select()`);
        await page.type('Pelo teclado');
        await page.key('Enter');
        await w.toast('Salvo');
        assert.strictEqual(deck.model.apps.at(-1).name, 'Pelo teclado');
        await tabTo('#mg-choose-picture');
        await press('#mg-hide');
        await w.toast('O botão saiu do celular');
        await press('#mg-remove');
        await page.waitFor(`document.activeElement?.classList.contains('mg-cancel')`, 'the focus on the safe answer');
        await press('.mg-confirm');
        await w.toast('App removido');
        await press('.overlay:not([hidden]) .overlay-close');
        await page.waitFor(`document.querySelector('.mg-apps') === null || document.querySelector('.mg-apps').closest('.overlay').hidden`, 'closed');
        assert.deepStrictEqual(page.errors, []);
      } finally { w.close(); }
    });

    const ALL = ['apps', 'windows', 'sound', 'pc', 'power'];
    const tabsScreen = async (w) => {
      await w.screen();
      await w.click('.mg-screens [data-screen="tabs"]');
      await w.page.waitFor(`document.querySelectorAll('.mg-tab').length === 5`, 'the tabs screen');
    };
    const tabRows = (w) => w.page.eval(`[...document.querySelectorAll('.mg-tab')].map((r) => r.dataset.tab + (r.classList.contains('off') ? ' off' : ''))`);
    const bar = (w) => w.page.eval(`[...document.querySelectorAll('#tabs .tab')].map((t) => t.dataset.section)`);
    const saved = async (w, sections) => {
      await w.page.waitFor(`JSON.stringify([...document.querySelectorAll('#tabs .tab')].map((t) => t.dataset.section)) === ${JSON.stringify(JSON.stringify(sections))} && !document.querySelector('.mg-switch[aria-label*="Energia"]').disabled`, `the tabs ${sections}`, 6000);
      assert.deepStrictEqual(deck.model.sections, sections);
    };

    await test('T09.1 each tab has a switch, and Apps stays on with the reason', async () => {
      reset();
      const w = await open();
      try {
        await tabsScreen(w);
        const switches = await w.page.eval(`[...document.querySelectorAll('.mg-tab')].map((r) => ({ tab: r.dataset.tab, on: r.querySelector('.mg-switch').getAttribute('aria-checked'), locked: r.querySelector('.mg-switch').disabled, note: r.querySelector('small').textContent }))`);
        assert.deepStrictEqual(switches.map((s) => [s.tab, s.on, s.locked]), ALL.map((tab) => [tab, 'true', tab === 'apps']));
        assert.match(switches[0].note, /sempre aparece/);
        await w.click('.mg-tab[data-tab="sound"] .mg-switch');
        await saved(w, ['apps', 'windows', 'pc', 'power']);
        assert.deepStrictEqual(await tabRows(w), ['apps', 'windows', 'pc', 'power', 'sound off']);
        await w.click('.mg-tab[data-tab="sound"] .mg-switch');
        await saved(w, ['apps', 'windows', 'pc', 'power', 'sound']);
        assert.deepStrictEqual(w.page.errors, []);
      } finally { w.close(); }
    });

    await test('T09.2 dragging with the mouse and the up and down buttons change the order, and the panel follows', async () => {
      reset();
      const w = await open();
      try {
        await tabsScreen(w);
        const mouse = async (from, to) => {
          const at = (tab) => w.page.center(`.mg-tab[data-tab="${tab}"] .ed-main`);
          const [a, b] = [await at(from), await at(to)];
          await w.page.mouse('mousePressed', a.x, a.y);
          for (let step = 1; step <= 8; step += 1) await w.page.mouse('mouseMoved', a.x + ((b.x - a.x) * step) / 8, a.y + ((b.y - a.y) * step) / 8);
          await w.page.mouse('mouseReleased', b.x, b.y);
        };
        await mouse('power', 'apps');
        await saved(w, ['power', 'apps', 'windows', 'sound', 'pc']);
        await mouse('power', 'sound');
        await saved(w, ['apps', 'windows', 'sound', 'power', 'pc']);
        await w.click('.mg-tab[data-tab="pc"] [aria-label="Subir PC"]');
        await saved(w, ['apps', 'windows', 'sound', 'pc', 'power']);
        await w.click('.mg-tab[data-tab="apps"] [aria-label="Descer Apps"]');
        await saved(w, ['windows', 'apps', 'sound', 'pc', 'power']);
        assert.strictEqual(await w.page.eval(`document.querySelector('.mg-tab[data-tab="windows"] [aria-label^="Subir"]').disabled && document.querySelector('.mg-tab[data-tab="power"] [aria-label^="Descer"]').disabled`), true);
        // a press without a drag changes nothing
        const before = posts(deck, '/api/manager/sections').length;
        const still = await w.page.center('.mg-tab[data-tab="sound"] .ed-main');
        await w.page.mouse('mousePressed', still.x, still.y);
        await w.page.mouse('mouseReleased', still.x, still.y);
        await sleep(400);
        assert.strictEqual(posts(deck, '/api/manager/sections').length, before);
        assert.deepStrictEqual(w.page.errors, []);
      } finally { w.close(); }
    });

    await test('T09.3 a refusal of the PC is explained in words and the screen shows what the PC has', async () => {
      reset();
      const w = await open();
      try {
        await tabsScreen(w);
        deck.model.refuseTabs = 'scheduled';
        await w.click('.mg-tab[data-tab="power"] .mg-switch');
        await w.page.waitFor(`/Cancele a contagem antes de esconder a aba Energia/.test(document.getElementById('mg-tabs-problem')?.textContent ?? '')`, 'the words');
        await w.page.waitFor(`document.querySelector('.mg-tab[data-tab="power"] .mg-switch').getAttribute('aria-checked') === 'true'`, 'back on');
        assert.deepStrictEqual(await bar(w), ALL);
        deck.model.refuseTabs = null;
        // changed somewhere else meanwhile: the new list shows, and the next change works
        deck.model.sections = ['apps', 'pc'];
        deck.model.tabsRevision += 1;
        await w.click('.mg-tab[data-tab="sound"] .mg-switch');
        await w.page.waitFor(`/mudadas em outro lugar/.test(document.getElementById('mg-tabs-problem')?.textContent ?? '')`, 'the conflict');
        await w.page.waitFor(`document.querySelectorAll('.mg-tab.off').length === 3`, 'the list of the PC');
        await w.click('.mg-tab[data-tab="sound"] .mg-switch');
        await saved(w, ['apps', 'pc', 'sound']);
        assert.strictEqual(await w.page.eval(`Boolean(document.getElementById('mg-tabs-problem'))`), false);
        deck.model.managerFails = 500;
        await w.click('.mg-tab[data-tab="pc"] .mg-switch');
        await w.page.waitFor(`/o disco do PC falhou/.test(document.getElementById('mg-tabs-problem')?.textContent ?? '')`, 'the error');
        assert.deepStrictEqual(await bar(w), ['apps', 'pc', 'sound']);
      } finally { w.close(); }
    });

    await test('T09.4 "Restaurar padrão" brings back the five tabs; leaving the apps with changes asks first', async () => {
      reset();
      deck.model.sections = ['power', 'apps'];
      const w = await open();
      try {
        await w.screen();
        await w.typeInto('#mg-name', 'Mudado');
        await w.click('.mg-screens [data-screen="tabs"]');
        assert.match(await w.sheet(), /Descartar alterações\?/);
        await w.click('.mg-cancel');
        await w.noSheet();
        assert.strictEqual(await w.value('#mg-name'), 'Mudado');
        await w.click('.mg-screens [data-screen="tabs"]');
        await w.click('.mg-confirm');
        await w.page.waitFor(`document.querySelectorAll('.mg-tab').length === 5`, 'the tabs screen');
        await w.click('#mg-tabs-default');
        await saved(w, ALL);
        assert.strictEqual(await w.page.eval(`document.getElementById('mg-tabs-default').disabled`), true);
        // files dragged in from here go to the apps screen
        await w.files(['C:\\a\\Arrastado.exe']);
        await w.toast('App adicionado');
        assert.strictEqual(await w.page.eval(`document.querySelector('.mg-screens [data-screen="apps"]').getAttribute('aria-pressed')`), 'true');
      } finally { w.close(); }
    });

    /** columns, rows and the keys in order, of the grid under the selector */
    const gridOf = (page, grid, key) => page.eval(`(() => {
      const element = document.querySelector(${JSON.stringify(grid)});
      const style = getComputedStyle(element);
      return { cols: style.gridTemplateColumns.split(' ').length, cells: element.children.length, keys: [...element.querySelectorAll('[${key}]')].map((k) => k.getAttribute('${key}')) };
    })()`);
    const painel = async (w) => {
      await w.click('#manager-status');
      await w.page.waitFor(`document.querySelectorAll('.mg-key').length >= 1`, 'the preview', 8000);
      await sleep(500);
    };
    const previewKeys = (w) => w.page.eval(`[...document.querySelectorAll('.mg-key')].map((k) => k.dataset.previewKey)`);
    const dragOn = async (w, from, to) => {
      const [a, b] = [await w.page.center(from), await w.page.center(to)];
      await w.page.mouse('mousePressed', a.x, a.y);
      for (let step = 1; step <= 8; step += 1) await w.page.mouse('mouseMoved', a.x + ((b.x - a.x) * step) / 8, a.y + ((b.y - a.y) * step) / 8);
      await w.page.mouse('mouseReleased', b.x, b.y);
    };
    const many = (count) => Array.from({ length: count }, (_, i) => ({ id: `p${i}`, name: `Programa ${i}`, hasIcon: false, iconVersion: '' }));

    await test('T10.1 with 4, 13 and 30 apps the preview has the columns, rows and order of the panel at 915×412 and 412×915', async () => {
      for (const count of [4, 13, 30]) {
        reset();
        deck.model.apps = many(count);
        deck.model.layout = { apps: [`a:p${count - 1}`, 'c:camera', 'a:p1'], shortcuts: [] };
        const w = await open({ keys: count + 1 });
        try {
          await painel(w);
          for (const [orientation, width, height] of [['landscape', 915, 412], ['portrait', 412, 915]]) {
            const phone = await open({ width, height, key: false, keys: count + 1 });
            try {
              await phone.page.waitFor(`document.querySelectorAll('.page[data-section="apps"] .tile[data-key]').length === ${count + 1}`, 'the keys of the phone');
              await sleep(500);
              await w.click(`.mg-preview [data-orientation="${orientation}"]`);
              await sleep(300);
              const real = await gridOf(phone.page, '.page[data-section="apps"] .grid', 'data-key');
              const drawn = await gridOf(w.page, '.mg-phone .grid', 'data-preview-key');
              assert.deepStrictEqual(drawn, real, `${count} apps, ${orientation}`);
            } finally { phone.close(); }
          }
        } finally { deck.model.layout = { apps: [], shortcuts: [] }; w.close(); }
      }
    });

    await test('T10.2 dragging a key with the mouse swaps it with another, or takes it to the end on an empty place, and the panel follows', async () => {
      reset();
      const w = await open();
      try {
        await painel(w);
        const start = await previewKeys(w);
        await dragOn(w, `.mg-key[data-preview-key="${start[0]}"]`, `.mg-key[data-preview-key="${start[2]}"]`);
        const swapped = [start[2], start[1], start[0], ...start.slice(3)];
        const shows = async (expected) => {
          await w.page.waitFor(`JSON.stringify([...document.querySelectorAll('.mg-key')].map((k) => k.dataset.previewKey)) === ${JSON.stringify(JSON.stringify(expected))} && JSON.stringify([...document.querySelectorAll('.page[data-section="apps"] .tile[data-key]')].map((k) => k.dataset.key)) === ${JSON.stringify(JSON.stringify(expected))}`, `the order ${expected}`, 4000);
          assert.deepStrictEqual(deck.model.layout.apps, expected);
        };
        await shows(swapped);
        assert.strictEqual(typeof posts(deck, '/api/layout').at(-1).body.revision, 'number');
        await dragOn(w, `.mg-key[data-preview-key="${swapped[1]}"]`, '.mg-phone .slot');
        await shows([swapped[0], ...swapped.slice(2), swapped[1]]);
        // another phone moved the keys first: said, and the order of the PC shows
        deck.model.layout = { apps: [...start].reverse(), shortcuts: [] };
        deck.model.revisions.layout.apps += 1;
        await dragOn(w, `.mg-key[data-preview-key="${swapped[0]}"]`, `.mg-key[data-preview-key="${swapped[2]}"]`);
        await w.page.waitFor(`/mudada em outro painel/.test(document.getElementById('toast').textContent)`, 'the notice');
        await shows([...start].reverse());
        assert.deepStrictEqual(w.page.errors.filter((error) => !/409/.test(error)), []);
      } finally { deck.model.layout = { apps: [], shortcuts: [] }; w.close(); }
    });

    await test('T10.3 dragging the tabs of the preview changes their order, and a chosen tab can be hidden', async () => {
      reset();
      const w = await open();
      try {
        await painel(w);
        await dragOn(w, '[data-preview-tab="power"]', '[data-preview-tab="apps"]');
        const bar = async (expected) => {
          await w.page.waitFor(`[...document.querySelectorAll('#tabs .tab')].map((t) => t.dataset.section).join() === '${expected.join()}' && [...document.querySelectorAll('[data-preview-tab]')].map((t) => t.dataset.previewTab).join() === '${expected.join()}'`, `the tabs ${expected}`, 4000);
          assert.deepStrictEqual(deck.model.sections, expected);
        };
        await bar(['power', 'apps', 'windows', 'sound', 'pc']);
        await w.click('[data-preview-tab="sound"]');
        await w.click('#mg-tab-toggle');
        await bar(['power', 'apps', 'windows', 'pc']);
        await w.click('#mg-tab-toggle');
        await bar(['power', 'apps', 'windows', 'pc', 'sound']);
        await w.click('[data-preview-tab="apps"]');
        assert.strictEqual(await w.page.eval(`Boolean(document.getElementById('mg-tab-toggle'))`), false, 'Apps cannot be hidden');
        assert.deepStrictEqual(w.page.errors, []);
      } finally { w.close(); }
    });

    await test('T10.4 a click on a key shows its properties, and no click in the preview runs anything on the PC', async () => {
      reset();
      deck.model.macros = [{ id: 'jogo', label: 'Modo jogo', page: 'apps', steps: 2 }];
      const w = await open();
      try {
        await painel(w);
        await w.click('.mg-key[data-preview-key="a:app3"]');
        assert.strictEqual(await w.value('#mg-name'), 'Chat');
        await w.typeInto('#mg-name', 'Conversa');
        // another key with something unsaved: asks first
        await w.click('.mg-key[data-preview-key="a:app1"]');
        assert.match(await w.sheet(), /Descartar alterações\?/);
        await w.click('.mg-cancel');
        await w.noSheet();
        assert.strictEqual(await w.value('#mg-name'), 'Conversa');
        await w.click('#mg-save');
        await w.toast('Salvo');
        await w.page.waitFor(`document.querySelector('.mg-key[data-preview-key="a:app3"]').getAttribute('aria-label') === 'Conversa'`, 'the new name in the preview');
        for (const key of await previewKeys(w)) {
          await w.click(`.mg-key[data-preview-key="${key}"]`);
          await sleep(60);
        }
        // a real press with the mouse too
        const at = await w.page.center('.mg-key[data-preview-key="m:jogo"]');
        await w.page.mouse('mousePressed', at.x, at.y);
        await w.page.mouse('mouseReleased', at.x, at.y);
        await w.page.waitFor(`document.getElementById('mg-edit-macro')`, 'the macro');
        assert.match(await w.page.eval(`document.querySelector('.mg-preview .ed-form').textContent`), /Modo jogo/);
        await w.click('.mg-key[data-preview-key="c:camera"]');
        assert.match(await w.page.eval(`document.querySelector('.mg-preview .ed-form').textContent`), /Câmera/);
        const ran = deck.model.calls.filter((call) => call.method === 'POST' && /^\/api\/(launch|macro|shortcut|camera|power|media|windows)/.test(call.path));
        assert.deepStrictEqual(ran, []);
        assert.strictEqual(posts(deck, '/api/layout').length, 0, 'a click is not a drag');
        await w.click('.mg-key[data-preview-key="m:jogo"]');
        await w.click('#mg-edit-macro');
        await w.page.waitFor(`document.querySelector('.ed-form input.ed-input')?.value === 'Modo jogo'`, 'the button editor on the macro', 6000);
      } finally { deck.model.macros = []; w.close(); }
    });

    await test('T10.5 a change made on a phone shows in the preview within 2 s', async () => {
      reset();
      const w = await open();
      try {
        await painel(w);
        const start = await previewKeys(w);
        deck.model.layout = { apps: [...start].reverse(), shortcuts: [] };
        deck.model.sections = ['apps', 'pc'];
        deck.model.macros = [{ id: 'nova', label: 'Do celular', page: 'apps', steps: 1 }];
        deck.model.pushPanel('refresh');
        await w.page.waitFor(`[...document.querySelectorAll('.mg-key')][0].dataset.previewKey === '${start.at(-1)}' && document.querySelector('.mg-key[data-preview-key="m:nova"]') && document.querySelectorAll('[data-preview-tab]').length === 2`, 'the changes of the phone', 2000);
      } finally { deck.model.layout = { apps: [], shortcuts: [] }; deck.model.macros = []; w.close(); }
    });

    await test('T10.6 and the validation: from 1280×720 to a full screen nothing is cut, and a panel is built on this one screen', async () => {
      reset();
      const w = await open();
      try {
        await painel(w);
        await w.files(['C:\\Jogos\\Corrida.exe']);
        await w.toast('App adicionado');
        await w.page.waitFor(`document.getElementById('mg-name').value === 'Corrida' && document.querySelector('.mg-key.selected')?.getAttribute('aria-label') === 'Corrida'`, 'the new key selected');
        await w.pickPicture('c.png', 'image/png', { width: 64, height: 64 });
        await w.page.waitFor(`document.querySelector('.mg-picture img')?.src.startsWith('blob:')`, 'the preview of the picture');
        await w.click('#mg-save');
        await w.toast('Salvo');
        await w.page.waitFor(`document.querySelector('.mg-key.selected img')?.naturalWidth === 64`, 'the picture on the key');
        for (const [width, height] of [[1280, 720], [1366, 768], [1920, 1080], [2560, 1440], [720, 480]]) {
          await w.page.setViewport(width, height);
          for (const orientation of ['landscape', 'portrait']) {
            await w.click(`.mg-preview [data-orientation="${orientation}"]`);
            await sleep(350);
            const box = await w.page.eval(`(() => {
              const r = (s) => document.querySelector(s).getBoundingClientRect();
              const phone = r('.mg-phone'); const room = r('.mg-room'); const form = r('.mg-preview .ed-form');
              return { fits: phone.left >= room.left - 1 && phone.right <= room.right + 1 && phone.height <= room.height + 1, form: form.right <= innerWidth + 1 && form.left >= -1, scroll: [document.body, document.querySelector('.mg-preview'), document.querySelector('.mg-preview').parentElement].some((e) => e.scrollWidth > e.clientWidth + 1), width: phone.width };
            })()`);
            const message = `${width}x${height} ${orientation}: ${JSON.stringify(box)}`;
            assert.ok(box.fits && box.form && !box.scroll, message);
            assert.ok(box.width > 120, message);
          }
        }
        assert.deepStrictEqual(w.page.errors, []);
      } finally { w.close(); }
    });

    await test('the screen fits the smallest window and a tall one, with nothing cut', async () => {
      reset();
      const w = await open({ width: 720, height: 480 });
      try {
        await w.screen();
        await w.files(['C:\\um\\caminho\\bem\\comprido\\para\\conferir\\o\\corte\\Um programa de nome comprido demais.exe']);
        await w.toast('App adicionado');
        for (const [width, height] of [[720, 480], [1280, 720], [600, 900]]) {
          await w.page.setViewport(width, height);
          await sleep(500);
          const cut = await w.page.eval(`[...document.querySelectorAll('.mg-apps button, .mg-apps input:not([type=file])')].filter((e) => { const r = e.getBoundingClientRect(); return r.width && (r.left < -1 || r.right > innerWidth + 1); }).map((e) => e.id || e.className)`);
          assert.deepStrictEqual(cut, [], `${width}x${height}`);
          assert.ok(await w.page.eval(`document.body.scrollWidth <= document.body.clientWidth`), `${width}x${height}`);
        }
      } finally { w.close(); }
    });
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
