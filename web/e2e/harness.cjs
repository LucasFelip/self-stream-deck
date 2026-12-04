'use strict';

// A browser without a window, driven over the DevTools protocol (no dependencies: Node's own WebSocket), and a fake
// deck server that serves the real public/ files with made-up answers for /api. Used by test/ui/*.test.js.

const fs = require('node:fs');
const http = require('node:http');
const os = require('node:os');
const path = require('node:path');
const { spawn, spawnSync } = require('node:child_process');

// No import from src/: the interface under test is the build of web/ (web/dist), served at / exactly as the agent does; SSD_WEB_DIST names another
// folder. The answers below are checked against contracts/openapi.yaml by tools/contract-test.
const WEB_DIST = path.resolve(process.env.SSD_WEB_DIST || path.join(__dirname, '..', 'dist'));
const TYPES = { '.html': 'text/html; charset=utf-8', '.js': 'text/javascript; charset=utf-8', '.mjs': 'text/javascript; charset=utf-8', '.css': 'text/css; charset=utf-8', '.svg': 'image/svg+xml', '.png': 'image/png', '.ico': 'image/x-icon', '.json': 'application/json', '.webmanifest': 'application/manifest+json', '.woff2': 'font/woff2' };
const isStaticPath = (pathname) => pathname === '/' || Boolean(TYPES[path.extname(pathname).toLowerCase()]);
function sendJson(res, status, body) {
  res.writeHead(status, { 'Content-Type': 'application/json; charset=utf-8', 'Cache-Control': 'no-store' });
  res.end(JSON.stringify(body));
}
function serveStatic(req, res, pathname) {
  let relative;
  const root = WEB_DIST;
  const local = pathname;
  try { relative = local === '/' ? 'index.html' : decodeURIComponent(local).replace(/^[/\\]+/, ''); } catch { return sendJson(res, 404, { error: 'not found' }); }
  const file = path.resolve(root, relative);
  const type = TYPES[path.extname(file).toLowerCase()];
  if (!type || !file.startsWith(root + path.sep)) return sendJson(res, 404, { error: 'not found' });
  return fs.readFile(file, (err, data) => {
    if (err) return sendJson(res, 404, { error: 'not found' });
    res.writeHead(200, { 'Content-Type': type, 'Cache-Control': 'no-cache' });
    return res.end(data);
  });
}
function readJson(req, limit = 4096) {
  return new Promise((resolve, reject) => {
    const chunks = [];
    let size = 0;
    req.on('data', (chunk) => { size += chunk.length; if (size > limit) { reject(new Error('body too large')); req.destroy(); } else chunks.push(chunk); });
    req.on('end', () => { try { resolve(chunks.length ? JSON.parse(Buffer.concat(chunks).toString('utf8')) : {}); } catch (err) { reject(err); } });
    req.on('error', reject);
  });
}

const BROWSERS = [
  process.env.CHROME_PATH,
  path.join(process.env.LOCALAPPDATA || '', 'BraveSoftware', 'Brave-Browser', 'Application', 'brave.exe'),
  path.join(process.env.ProgramFiles || '', 'BraveSoftware', 'Brave-Browser', 'Application', 'brave.exe'),
  path.join(process.env.ProgramFiles || '', 'Google', 'Chrome', 'Application', 'chrome.exe'),
  path.join(process.env['ProgramFiles(x86)'] || '', 'Microsoft', 'Edge', 'Application', 'msedge.exe'),
  '/usr/bin/google-chrome',
  '/usr/bin/chromium',
].filter(Boolean);

const findBrowser = () => BROWSERS.find((candidate) => fs.existsSync(candidate)) || null;

const sleep = (ms) => new Promise((resolve) => setTimeout(resolve, ms));

/** The deck server with canned data. `calls` records every request; `state` can be changed by a test between steps. */
async function fakeDeck() {
  const apps = ['Navegador', 'Terminal', 'Editor', 'Chat', 'Música', 'Jogos'].map((name, i) => ({ id: `app${i}`, name, hasIcon: false, iconVersion: '' }));
  const model = {
    apps, // a test can replace it (before opening a page) to get an Apps section with several pages
    calls: [],
    down: false, // true: the PC "went away" (the state answers 503)
    layout: { apps: [], shortcuts: [] },
    sections: ['apps', 'windows', 'sound', 'pc', 'power'], // the tabs the manager chose
    managerKey: 'chave-de-teste-do-gerenciador', // what /api/manager/* asks for
    // how many times each saved list changed; a test bumps one to play a save made on another phone
    revisions: { shortcuts: 1, macros: 1, apps: 1, layout: { apps: 1, shortcuts: 1 } },
    power: { enabled: true, hibernate: false, fastStartup: false, uptimeSec: 3 * 3600, lastBoot: '2026-10-22T08:00:00', rebootPending: false, scheduled: null, openApps: [{ name: 'Navegador', count: 2 }, { name: 'Editor', count: 1 }] },
    // what the Janelas and PC pages ask for: coherent canned answers (a test can change them between steps)
    drives: [{ name: 'C:', label: 'Sistema', totalGB: 500, freeGB: 200 }, { name: 'D:', label: 'Laika', totalGB: 730, freeGB: 195 }, { name: 'E:', label: 'Strelka', totalGB: 466, freeGB: 408 }], // the disk card's drives
    infoFails: false, // true: GET /api/monitor/info answers 500
    noGpu: false, // true: the sample has no GPU
    windows: [
      { handle: 101, title: 'Documento - Editor', app: 'Editor', appId: null, iconVersion: '', state: 0, monitor: 0, x: 100, y: 80, w: 900, h: 600 },
      { handle: 102, title: 'Navegador', app: 'Navegador', appId: null, iconVersion: '', state: 2, monitor: 0, x: 0, y: 0, w: 1920, h: 1040 },
      { handle: 103, title: 'Terminal', app: 'Terminal', appId: null, iconVersion: '', state: 1, monitor: 0, x: 0, y: 0, w: 0, h: 0 },
    ],
    screens: [{ device: 'DISPLAY1', left: 0, top: 0, width: 1920, height: 1080, primary: true, brightness: 60 }],
    // the Som page: devices and per-app sessions, and what is playing (a test can change them before opening a page)
    audio: {
      playback: [{ id: 'out1', name: 'Alto-falantes (Realtek)', adapter: 'Realtek', default: true, level: 40, muted: false }, { id: 'out2', name: 'Fone Bluetooth', adapter: 'BT', default: false, level: 70, muted: false }],
      capture: [{ id: 'in1', name: 'Microfone (USB)', adapter: 'USB', default: true, level: 80, muted: false }, { id: 'in2', name: 'Microfone do headset', adapter: 'BT', default: false, level: 60, muted: false }],
      sessions: [{ pid: 0, system: true, label: 'Sons do sistema', active: false, level: 100, muted: false }, { pid: 11, system: false, label: 'Navegador', active: true, level: 55, muted: false }],
    },
    media: { current: 's1', sessions: [{ id: 's1', app: 'Spotify', status: 'playing', title: 'Uma faixa com um nome bem comprido para testar o corte', artist: 'Banda', album: 'Disco', duration: 215, position: 42, canPlay: true, canPause: true, canPrev: true, canNext: true, canSeek: true, hasArt: false, artKey: 'k1' }] },
    state: { running: ['app0'], open: [], scheduled: null, mic: { available: true, muted: false }, volume: { level: 40, muted: false }, playing: null, miniPlayer: true, ui: 1, appsRev: 1 },
  };
  const streams = new Set(); // open event streams that asked for the game topic
  const sendGame = (res) => res.write(`event: game\ndata: ${JSON.stringify(model.fps)}\n\n`);
  model.pushGame = () => { for (const res of streams) sendGame(res); };
  // what Windows kept quiet from the chosen apps; a test pushes a new list with model.pushNotifications()
  model.notifications = { access: 'allowed', notifications: [] };
  const noticeStreams = new Set();
  model.pushNotifications = (list) => {
    if (list) model.notifications = list;
    for (const res of noticeStreams) res.write(`event: notifications
data: ${JSON.stringify(model.notifications)}

`);
  };
  // the webhooks (ADR 0010): the queue of panel events and the pushed values; a test calls model.pushPanel() / model.pushValues()
  model.panel = { seq: 0, events: [] };
  model.pushed = { values: {}, version: 0 };
  const hookStreams = new Set();
  const sendHooks = (res, name, value) => res.write(`event: ${name}
data: ${JSON.stringify(value)}

`);
  model.pushPanel = (kind, data = null) => {
    model.panel.seq += 1;
    model.panel.events.push({ seq: model.panel.seq, kind, data, at: Date.now() });
    for (const [res, topics] of hookStreams) if (topics.includes('panel')) sendHooks(res, 'panel', model.panel);
  };
  model.pushValues = (values) => {
    model.pushed = { values, version: model.pushed.version + 1 };
    for (const [res, topics] of hookStreams) if (topics.includes('push')) sendHooks(res, 'push', model.pushed);
  };
  // the automation rules (ADR 0011): where they stand, and the pauses the panel asked for
  model.rulesStatus = { rules: [], active: [], pausedUntil: null, error: null };
  // a test can replace them (before opening a page) to get several pages of Atalhos or macros on the pages
  model.shortcuts = [{ id: 'copy', label: 'Copiar', keys: 'ctrl+c', display: 'Ctrl+C' }, { id: 'paste', label: 'Colar', keys: 'ctrl+v', display: 'Ctrl+V' }];
  model.macros = [];
  model.hidden = []; // app ids the editor hid from the deck
  // the manager's routes (the window of the PC): an app added by it carries `custom`, `path`, `args` and `cwd`
  model.refuse = {}; // path -> the reason adding it is refused with
  model.inUse = {}; // app id -> the macros that keep it from being removed
  model.managerFails = 0; // not zero: every manager change answers this status
  model.uploads = {}; // app id -> the bytes of the picture the manager sent
  model.refuseTabs = null; // 'scheduled': saving the tabs is refused for that reason
  model.tabsRevision = 1;
  // the phone camera as the PC webcam: what the PC says about the stream, whether anybody uses the picture, and the direct virtual camera
  model.direct = { name: 'Stream Deck Camera', installed: false, inUse: false, busy: false };
  model.cameraStatus = { live: false, fps: 0, kbps: 0, viewers: 0, wanted: false, ageMs: null };
  model.cameraWanted = true;
  model.frames = 0;

  // the pictures and the live numbers a test (or the screenshots) can give the deck: model.icons[id] = svg text, model.sampleHook = (sample) => sample
  model.icons = {};
  const monitorStreams = new Set();
  model.pushMonitor = () => { for (const res of monitorStreams) res.write(`event: monitor
data: ${JSON.stringify(sampleReply())}

`); };
  const sampleReply = () => (model.sampleHook || ((sample) => sample))({
    cpu: { usage: 23, freqMHz: 4200, temp: 51, tempSource: 'fake', power: 40, processes: 210, threads: 3100, cores: [10, 20, 30, 40] },
    memory: { usedPct: 48, usedMB: 15000, totalMB: 32000, commitUsedMB: 20000, commitLimitMB: 40000 },
    gpu: model.noGpu ? null : { name: 'NVIDIA GeForce RTX 4070', usage: 35, memUsedMB: 4000, memTotalMB: 12000, temp: 60, power: 120, powerLimit: 200, fan: 40, clock: 2100 },
    disk: { total: { active: 5, readBps: 1000, writeBps: 2000 }, drives: model.drives },
    network: [{ name: 'Ethernet', downBps: 5000, upBps: 1000, speed: '1 Gbps' }],
    fps: model.fps ?? null,
  });
  const processesReply = () => ({
    cpu: ['Navegador', 'Editor', 'Terminal', 'Chat', 'Musica', 'Jogos'].map((name, i) => ({ name, cpu: 12 - i, memMB: 800 - i * 50, count: i + 1 })),
    mem: ['Jogos', 'Navegador', 'Editor', 'Chat', 'Terminal', 'Musica'].map((name, i) => ({ name, cpu: i, memMB: 4000 - i * 300, count: 1 })),
  });
  const infoReply = () => ({
    host: 'PC-TESTE',
    user: 'tester',
    os: { name: 'Microsoft Windows 11 Pro', version: '10.0', build: '26100', arch: '64-bit', installed: '2025-01-01T00:00:00', lastBoot: '2026-10-22T08:00:00' },
    cpu: { name: 'CPU de teste', cores: 8, threads: 16, maxMHz: 4500, l2KB: 8192, l3KB: 32768 },
    memory: { totalGB: 32, modules: [{ slot: 'DIMM1', sizeGB: 16, type: 'DDR5', speed: 6000 }] },
    gpus: [{ name: 'GPU de teste', vramGB: 12, driver: '1.0' }],
    board: { maker: 'Fabricante', model: 'Modelo', bios: '1.0', biosDate: '2025-01-01T00:00:00' },
    storage: [{ model: 'NVMe de teste', sizeGB: 1000, type: 'SSD', bus: 'NVMe' }],
    network: [{ name: 'Ethernet', ip: '192.168.0.2', speed: '1 Gbps', mac: 'AA:BB:CC:DD:EE:FF' }],
    monitors: [{ name: 'Tela 1', primary: true, width: 1920, height: 1080 }],
    drives: [{ name: 'C:', label: 'Sistema', fs: 'NTFS', totalGB: 500, freeGB: 200 }],
  });

  const readBytes = (req) => new Promise((resolve) => {
    const chunks = [];
    req.on('data', (chunk) => chunks.push(chunk));
    req.on('end', () => resolve(Buffer.concat(chunks)));
  });
  let version = 0;
  // like the agent: only the key opens these, and every change says which apps there are now
  function managerRoute(req, res, url, body) {
    if (req.headers['x-manager-key'] !== model.managerKey) return sendJson(res, 401, { error: 'unauthorized' });
    const [, , , , id, field] = url.pathname.split('/');
    const original = (app) => app.originalName ?? app.name;
    if (req.method === 'GET') {
      return sendJson(res, 200, { apps: model.apps.map((app) => ({
        id: app.id, name: app.name, originalName: original(app), source: app.custom ? 'custom' : 'taskbar', hidden: model.hidden.includes(app.id),
        hasIcon: Boolean(app.hasIcon || model.uploads[app.id]), iconVersion: app.iconVersion || '', missing: Boolean(app.missing),
        renamed: app.name !== original(app), ownIcon: Boolean(model.uploads[app.id]), ...(app.custom ? { path: app.path, args: app.args, cwd: app.cwd } : {}),
      })) });
    }
    if (model.managerFails) return sendJson(res, model.managerFails, { error: 'o disco do PC falhou' });
    const done = (more = {}) => { model.state = { ...model.state, appsRev: model.state.appsRev + 1 }; sendJson(res, 200, { ok: true, ...more }); model.pushPanel('refresh'); };
    if (!id) {
      const reason = model.refuse[body.path];
      if (reason) return sendJson(res, reason === 'duplicate' ? 409 : 400, { error: reason, reason });
      const name = body.path.split(/[\\/]/).pop().replace(/\.[^.]+$/, '');
      const added = { id: `x${String(model.apps.length).padStart(12, '0')}`, name, originalName: name, hasIcon: false, iconVersion: '', custom: true, path: body.path, args: '', cwd: '' };
      model.apps = [...model.apps, added];
      return done({ id: added.id });
    }
    const app = model.apps.find((candidate) => candidate.id === id);
    if (!app) return sendJson(res, 404, { error: 'unknown app' });
    const change = (part) => { model.apps = model.apps.map((candidate) => (candidate.id === id ? { ...candidate, ...part } : candidate)); };
    if (field === 'name') change({ originalName: original(app), name: req.method === 'DELETE' ? original(app) : body.name });
    else if (field === 'icon') {
      if (req.method === 'DELETE') delete model.uploads[id];
      else model.uploads[id] = body;
      version += 1;
      change({ iconVersion: req.method === 'DELETE' ? '' : `own${version}` });
    } else if (!app.custom) return sendJson(res, 409, { error: 'pinned', reason: 'taskbar' });
    else if (req.method === 'DELETE') {
      if (model.inUse[id]) return sendJson(res, 409, { error: 'macros use this app', reason: 'in-use', macros: model.inUse[id] });
      model.apps = model.apps.filter((candidate) => candidate.id !== id);
    } else {
      if (body.cwd === 'pasta-que-nao-existe') return sendJson(res, 400, { error: 'folder', reason: 'folder' });
      change({ args: body.args ?? app.args, cwd: body.cwd ?? app.cwd });
    }
    return done();
  }

  const server = http.createServer(async (req, res) => {
    const url = new URL(req.url, 'http://localhost');
    if (req.method === 'GET' && isStaticPath(url.pathname)) return serveStatic(req, res, url.pathname);
    const picture = req.method === 'POST' && /^\/api\/manager\/apps\/[^/]+\/icon$/.test(url.pathname);
    const body = picture ? await readBytes(req) : req.method === 'POST' ? await readJson(req, 64 * 1024).catch(() => ({})) : undefined;
    model.calls.push({ method: req.method, path: url.pathname, body, topics: url.searchParams.get('topics') });
    const key = `${req.method} ${url.pathname}`;
    const own = req.method === 'GET' && url.pathname.startsWith('/api/icon/') ? model.uploads[url.pathname.slice('/api/icon/'.length)] : null;
    if (own) {
      res.writeHead(200, { 'Content-Type': 'image/png', 'Cache-Control': 'no-store' });
      return res.end(own);
    }
    if (req.method === 'GET' && url.pathname.startsWith('/api/icon/') && model.icons[url.pathname.slice('/api/icon/'.length)]) {
      res.writeHead(200, { 'Content-Type': 'image/svg+xml', 'Cache-Control': 'no-store' });
      return res.end(model.icons[url.pathname.slice('/api/icon/'.length)]);
    }
    // like the agent: only the id, the name and the icon, and a picture the manager sent counts as one
    if (key === 'GET /api/apps') return sendJson(res, 200, { host: 'PC-TESTE', apps: model.apps.filter((app) => !model.hidden.includes(app.id)).map((app) => ({ id: app.id, name: app.name, hasIcon: Boolean(app.hasIcon || model.uploads?.[app.id]), iconVersion: app.iconVersion || '' })) });
    if (key === 'GET /api/state') return model.down ? sendJson(res, 503, { error: 'down' }) : sendJson(res, 200, model.state);
    if (key === 'GET /api/shortcuts') return sendJson(res, 200, { shortcuts: model.shortcuts.map(({ id, label, display }) => ({ id, label, display })) });
    if (key === 'GET /api/macros') return sendJson(res, 200, { macros: model.macros.map((macro) => ({ id: macro.id, label: macro.label, page: macro.page || 'shortcuts', steps: Array.isArray(macro.steps) ? macro.steps.length : macro.steps })) });
    if (key === 'GET /api/editor') {
      if (model.editorOff) return sendJson(res, 403, { error: 'the editor is turned off in config.json' });
      const pick = (list) => list.map(({ id, name, adapter }) => ({ id, name, adapter }));
      return sendJson(res, 200, {
        shortcuts: model.shortcuts,
        macros: model.macros.map((macro) => ({ id: macro.id, label: macro.label, page: macro.page || 'shortcuts', steps: Array.isArray(macro.steps) ? macro.steps : [{ type: 'wait', ms: 100 }] })),
        apps: model.apps.map((app) => ({ ...app, hidden: model.hidden.includes(app.id), canPlace: true })),
        devices: { playback: pick(model.audio.playback), capture: pick(model.audio.capture) },
        screens: model.screens.length || 1,
        revisions: { shortcuts: model.revisions.shortcuts, macros: model.revisions.macros, apps: model.revisions.apps },
      });
    }
    const layoutNow = () => ({ ...model.layout, sections: model.sections, revisions: { ...model.revisions.layout, sections: model.tabsRevision } });
    if (key === 'GET /api/layout') return sendJson(res, 200, layoutNow());
    if (url.pathname.startsWith('/api/manager/apps')) return managerRoute(req, res, url, body);
    if (key === 'POST /api/manager/sections') {
      if (req.headers['x-manager-key'] !== model.managerKey) return sendJson(res, 401, { error: 'unauthorized' });
      if (model.managerFails) return sendJson(res, model.managerFails, { error: 'o disco do PC falhou' });
      if (model.refuseTabs) return sendJson(res, 409, { error: 'refused', reason: model.refuseTabs });
      if (body.revision !== undefined && body.revision !== model.tabsRevision) return sendJson(res, 409, { error: 'changed' });
      model.sections = body.sections;
      model.tabsRevision += 1;
      sendJson(res, 200, { sections: model.sections, revision: model.tabsRevision });
      return model.pushPanel('refresh');
    }
    if (key === 'GET /api/manager/ping') {
      return req.headers['x-manager-key'] === model.managerKey ? sendJson(res, 200, { ok: true }) : sendJson(res, 401, { error: 'unauthorized' });
    }
    if (key === 'GET /api/pair-code') return sendJson(res, 200, { code: 'codigo-de-teste' });
    const changed = () => sendJson(res, 409, { error: 'this list was changed somewhere else after it was read' });
    const stale = (now) => body.revision !== undefined && body.revision !== now;
    if (key === 'POST /api/layout') {
      if (model.layoutDelayMs) await sleep(model.layoutDelayMs); // a slow PC
      if (stale(model.revisions.layout[body.page])) return changed();
      model.layout = { ...model.layout, [body.page]: body.order };
      model.revisions.layout[body.page] += 1;
      return sendJson(res, 200, layoutNow());
    }
    if (key === 'GET /api/monitor/fps') return sendJson(res, 200, model.fps ?? null);
    if (key === 'GET /api/windows') return sendJson(res, 200, { windows: model.windows });
    if (key === 'GET /api/screens') return sendJson(res, 200, { monitors: model.screens });
    if (key === 'GET /api/monitor/sample') return sendJson(res, 200, sampleReply());
    if (key === 'GET /api/monitor/processes') return sendJson(res, 200, processesReply());
    if (key === 'GET /api/monitor/info') return model.infoFails ? sendJson(res, 500, { error: 'sem leitura' }) : sendJson(res, 200, infoReply());
    if (key === 'GET /api/power') return sendJson(res, 200, model.power);
    if (key === 'GET /api/hook/push') return sendJson(res, 200, model.pushed);
    if (key === 'GET /api/rules') return sendJson(res, 200, model.rulesStatus);
    if (key === 'POST /api/rules/pause') {
      model.rulesStatus = { ...model.rulesStatus, pausedUntil: body.minutes ? Date.now() + body.minutes * 60000 : null };
      return sendJson(res, 200, { ok: true, pausedUntil: model.rulesStatus.pausedUntil });
    }
    if (key === 'GET /api/audio') return sendJson(res, 200, model.audio);
    if (key === 'GET /api/media') return sendJson(res, 200, model.media);
    if (key === 'GET /api/volume') return sendJson(res, 200, model.state.volume);
    if (url.pathname === '/api/events') {
      // The push stream sends the current value of windows / monitor / processes / power when they are subscribed and nothing
      // after that (every request records the topics it asked for). The "game" topic is sent at once if model.fps is set and
      // again on every model.pushGame().
      res.writeHead(200, { 'Content-Type': 'text/event-stream' });
      res.write(': ok\n\n');
      const topics = (url.searchParams.get('topics') || '').split(',');
      if (topics.includes('power')) res.write(`event: power\ndata: ${JSON.stringify(model.power)}\n\n`);
      // like the real server: a topic's current value arrives as soon as it is subscribed
      const push = (name, value) => res.write(`event: ${name}\ndata: ${JSON.stringify(value)}\n\n`);
      if (topics.includes('audio')) push('audio', model.audio);
      if (topics.includes('media')) push('media', model.media);
      if (topics.includes('windows')) push('windows', { windows: model.windows });
      if (topics.includes('monitor')) {
        monitorStreams.add(res);
        res.on('close', () => monitorStreams.delete(res));
        push('monitor', sampleReply());
      }
      if (topics.includes('processes')) push('processes', processesReply());
      if (topics.includes('notifications')) {
        noticeStreams.add(res);
        res.on('close', () => noticeStreams.delete(res));
        push('notifications', model.notifications);
      }
      if (topics.includes('panel') || topics.includes('push')) {
        hookStreams.add([res, topics]);
        res.on('close', () => { for (const entry of hookStreams) if (entry[0] === res) hookStreams.delete(entry); });
        if (topics.includes('panel')) push('panel', model.panel);
        if (topics.includes('push')) push('push', model.pushed);
      }
      if (topics.includes('game')) {
        streams.add(res);
        res.on('close', () => streams.delete(res));
        if (model.fps) sendGame(res);
      }
      return undefined;
    }
    if (key === 'POST /api/mic') return sendJson(res, 200, { available: true, muted: true });
    if (key === 'POST /api/volume') {
      // like the PC: a level sets the volume (and unmutes), muted: "toggle" flips the mute
      const now = model.state.volume;
      model.state.volume = { level: body.level ?? now.level, muted: body.muted === 'toggle' ? !now.muted : (body.muted ?? (body.level === undefined ? now.muted : false)) };
      return sendJson(res, 200, model.state.volume);
    }
    if (key === 'GET /api/camera/status') return sendJson(res, 200, { ...model.cameraStatus, link: 'http://127.0.0.1:7878/camera.html', direct: model.direct });
    if (key === 'POST /api/camera/frame') {
      model.frames += 1;
      // the PC takes a while to answer (a link with some latency): model.frameDelayMs
      return setTimeout(() => { res.writeHead(204, { 'X-Camera-Wanted': model.cameraWanted ? '1' : '0' }); res.end(); }, model.frameDelayMs || 0);
    }
    if (key === 'POST /api/camera/direct/install' || key === 'POST /api/camera/direct/uninstall') {
      model.direct = { ...model.direct, installed: key.endsWith('/install') };
      return sendJson(res, 200, model.direct);
    }
    // the button editor saves like the real agent: ids for the new items, the same list back
    if (key === 'POST /api/editor/shortcuts') {
      if (stale(model.revisions.shortcuts)) return changed();
      let n = 0;
      model.shortcuts = body.items.map((item) => ({ id: item.id || `atalho-${(n += 1)}${Date.now() % 1000}`, label: item.label, keys: item.keys, display: item.keys.split('+').map((token) => token.charAt(0).toUpperCase() + token.slice(1)).join('+') }));
      return sendJson(res, 200, { shortcuts: model.shortcuts, revision: (model.revisions.shortcuts += 1) });
    }
    if (key === 'POST /api/editor/macros') {
      if (stale(model.revisions.macros)) return changed();
      let n = 0;
      model.macros = body.items.map((item) => ({ id: item.id || `macro-${(n += 1)}${Date.now() % 1000}`, label: item.label, page: item.page || 'shortcuts', steps: item.steps }));
      return sendJson(res, 200, { macros: model.macros, revision: (model.revisions.macros += 1) });
    }
    if (key === 'POST /api/editor/apps') {
      if (stale(model.revisions.apps)) return changed();
      model.hidden = body.hidden;
      return sendJson(res, 200, { ok: true, revision: (model.revisions.apps += 1) });
    }
    // the answers the real agent gives (contracts/openapi.yaml), so a page that reads them is tested against the truth
    if (req.method === 'POST' && url.pathname.startsWith('/api/launch/')) return sendJson(res, 200, { ok: true, name: model.apps.find((app) => app.id === url.pathname.split('/').pop())?.name || 'App', action: 'launched' });
    if (req.method === 'POST' && url.pathname.startsWith('/api/shortcut/')) return sendJson(res, 200, { ok: true, label: model.shortcuts.find((item) => item.id === url.pathname.split('/').pop())?.label || '' });
    if (req.method === 'POST' && url.pathname.startsWith('/api/macro/')) return sendJson(res, 200, { ok: true, label: 'Macro', steps: [{ type: 'volume', ok: true }], client: model.macroClient || [] });
    if (req.method === 'POST') return sendJson(res, 200, { ok: true });
    return sendJson(res, 404, { error: 'not in the fake deck' });
  });
  await new Promise((resolve) => server.listen(0, '127.0.0.1', resolve));
  return { model, url: `http://127.0.0.1:${server.address().port}`, close: () => server.close() };
}

/** Removes profiles (and the browsers still using them) left by an earlier run that was killed before it could clean up. */
function sweepStaleProfiles(maxAgeMs = 10 * 60 * 1000) {
  const stale = [];
  try {
    for (const entry of fs.readdirSync(os.tmpdir(), { withFileTypes: true })) {
      if (!entry.isDirectory() || !entry.name.startsWith('ssd-ui-')) continue;
      const dir = path.join(os.tmpdir(), entry.name);
      try { if (Date.now() - fs.statSync(dir).mtimeMs > maxAgeMs) stale.push(dir); } catch { /* gone already */ }
    }
  } catch { return; }
  if (!stale.length) return;
  if (process.platform === 'win32') {
    const names = stale.map((dir) => `'*${path.basename(dir)}*'`).join(',');
    const script = `$n = @(${names}); Get-CimInstance Win32_Process | Where-Object { $c = $_.CommandLine; $c -and ($n | Where-Object { $c -like $_ }) } | ForEach-Object { Stop-Process -Id $_.ProcessId -Force -ErrorAction SilentlyContinue }`;
    spawnSync('powershell', ['-NoProfile', '-Command', script], { stdio: 'ignore' });
  }
  for (const dir of stale) {
    try { fs.rmSync(dir, { recursive: true, force: true, maxRetries: 20, retryDelay: 250 }); } catch { /* still locked */ }
  }
}

/** Starts the browser, returns { open(url) -> page, close() }. A page has eval, click, touch helpers, waitFor, errors. */
async function launchBrowser({ width = 412, height = 915 } = {}) {
  const exe = findBrowser();
  if (!exe) return null;
  sweepStaleProfiles();
  const profile = fs.mkdtempSync(path.join(os.tmpdir(), 'ssd-ui-'));
  const proc = spawn(exe, ['--headless=new', '--remote-debugging-port=0', `--user-data-dir=${profile}`, '--no-first-run', '--disable-gpu', '--disable-extensions', '--mute-audio', 'about:blank'], { stdio: 'ignore' });

  // Stops the browser and deletes its profile (~120 MB). Retries because the browser's helpers (e.g. the crashpad handler)
  // can hold files for a moment after the kill, and also runs on process exit so an aborted test run never leaves it behind.
  let cleaned = false;
  function cleanup() {
    if (cleaned) return;
    cleaned = true;
    process.removeListener('exit', cleanup);
    // On Windows the process we started can be only a launcher: the real browser (and its helpers) is found by its profile folder
    if (process.platform === 'win32') {
      const script = `Get-CimInstance Win32_Process | Where-Object { $_.CommandLine -like '*${path.basename(profile)}*' } | ForEach-Object { Stop-Process -Id $_.ProcessId -Force -ErrorAction SilentlyContinue }`;
      spawnSync('powershell', ['-NoProfile', '-Command', script], { stdio: 'ignore' });
    }
    proc.kill();
    try { fs.rmSync(profile, { recursive: true, force: true, maxRetries: 20, retryDelay: 250 }); } catch { /* still locked: nothing more to do */ }
  }
  process.on('exit', cleanup);

  let port = null;
  for (let i = 0; i < 300 && !port; i += 1) { // up to 30 s: a busy machine (several browsers open) can take longer than 10 s
    await sleep(100);
    try { port = Number(fs.readFileSync(path.join(profile, 'DevToolsActivePort'), 'utf8').split('\n')[0]); } catch { /* not written yet */ }
  }
  if (!port) { cleanup(); throw new Error('the browser did not open its debugging port'); }

  // `script` runs before the page's own scripts (e.g. to fake window.Android)
  async function open(url, { script } = {}) {
    const target = await (await fetch(`http://127.0.0.1:${port}/json/new?about:blank`, { method: 'PUT' })).json();
    const socket = new WebSocket(target.webSocketDebuggerUrl);
    await new Promise((resolve, reject) => { socket.onopen = resolve; socket.onerror = reject; });
    let id = 0;
    const waiting = new Map();
    const errors = [];
    socket.onmessage = ({ data }) => {
      const message = JSON.parse(data);
      if (message.id && waiting.has(message.id)) {
        const { resolve, reject } = waiting.get(message.id);
        waiting.delete(message.id);
        return message.error ? reject(new Error(message.error.message)) : resolve(message.result);
      }
      if (message.method === 'Runtime.exceptionThrown') errors.push(message.params.exceptionDetails.exception?.description || message.params.exceptionDetails.text);
      if (message.method === 'Runtime.consoleAPICalled' && message.params.type === 'error') errors.push(message.params.args.map((a) => a.value || a.description).join(' '));
      return undefined;
    };
    const send = (method, params = {}) => new Promise((resolve, reject) => { id += 1; waiting.set(id, { resolve, reject }); socket.send(JSON.stringify({ id, method, params })); });

    await send('Runtime.enable');
    await send('Emulation.setDeviceMetricsOverride', { width, height, deviceScaleFactor: 1, mobile: true });
    await send('Emulation.setTouchEmulationEnabled', { enabled: true });
    if (script) await send('Page.enable');
    if (script) await send('Page.addScriptToEvaluateOnNewDocument', { source: script });
    await send('Page.navigate', { url });

    const page = {
      errors,
      async eval(expression) {
        const { result, exceptionDetails } = await send('Runtime.evaluate', { expression, awaitPromise: true, returnByValue: true });
        if (exceptionDetails) throw new Error(exceptionDetails.exception?.description || exceptionDetails.text);
        return result.value;
      },
      async waitFor(expression, what = expression, timeout = 6000) {
        const until = Date.now() + timeout;
        while (Date.now() < until) {
          if (await page.eval(`Boolean(${expression})`).catch(() => false)) return;
          await sleep(60);
        }
        throw new Error(`timed out waiting for: ${what}`);
      },
      /** the centre of the first element matching the selector, in page coordinates, once it has stopped moving (pages slide) */
      async center(selector) {
        const read = () => page.eval(`(() => { const r = document.querySelector(${JSON.stringify(selector)}).getBoundingClientRect(); return { x: Math.round(r.left + r.width / 2), y: Math.round(r.top + r.height / 2) }; })()`);
        let last = await read();
        for (let i = 0; i < 40; i += 1) {
          await sleep(80);
          const now = await read();
          if (now.x === last.x && now.y === last.y) return now;
          last = now;
        }
        return last;
      },
      /** resizes the emulated screen (a rotation) */
      setViewport: (w, hgt) => send('Emulation.setDeviceMetricsOverride', { width: w, height: hgt, deviceScaleFactor: 1, mobile: true }),
      touch: (type, x, y) => send('Input.dispatchTouchEvent', { type, touchPoints: type === 'touchEnd' ? [] : [{ x, y }] }),
      async tap(selector) {
        const { x, y } = await page.center(selector);
        await page.touch('touchStart', x, y);
        await page.touch('touchEnd', x, y);
      },
      /** hold on a key until it lifts, then drag to another and let go */
      async holdAndDrag(fromSelector, toSelector, holdMs = 700) {
        const from = await page.center(fromSelector);
        const to = await page.center(toSelector);
        await page.touch('touchStart', from.x, from.y);
        await sleep(holdMs);
        for (let step = 1; step <= 8; step += 1) {
          await page.touch('touchMove', from.x + ((to.x - from.x) * step) / 8, from.y + ((to.y - from.y) * step) / 8);
          await sleep(30);
        }
        await page.touch('touchEnd', to.x, to.y);
      },
      /** a key pressed on the keyboard, on whatever has the focus */
      async key(name) {
        const keys = { Tab: [9, '\t'], Enter: [13, '\r'], Space: [32, ' '], Escape: [27, ''] };
        const [code, text] = keys[name];
        const event = { key: name === 'Space' ? ' ' : name, code: name, windowsVirtualKeyCode: code };
        await send('Input.dispatchKeyEvent', { type: 'keyDown', ...event, ...(text ? { text } : {}) });
        await send('Input.dispatchKeyEvent', { type: 'keyUp', ...event });
      },
      /** a mouse button pressed, moved or released at a point */
      mouse: (type, x, y) => send('Input.dispatchMouseEvent', { type, x, y, button: 'left', buttons: type === 'mouseReleased' ? 0 : 1, clickCount: 1 }),
      /** text typed into whatever has the focus */
      type: (text) => send('Input.insertText', { text }),
      /** a PNG of the page, written to `file` (for looking at a layout by hand) */
      async shot(file) {
        const { data } = await send('Page.captureScreenshot', { format: 'png' });
        fs.writeFileSync(file, Buffer.from(data, 'base64'));
      },
      close: () => { socket.close(); },
    };
    return page;
  }

  return {
    open,
    close: cleanup,
  };
}

module.exports = { fakeDeck, launchBrowser, findBrowser, sleep };
