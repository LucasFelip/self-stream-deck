'use strict';

// Rotating the phone keeps the person on the same tab: at rest, in the middle of a slide (a tab, or a finger that has just let go) and
// with the finger still down, in both directions. And what comes right after a turn is followed: a tab, a drag (also at an angle), a
// webhook, a script. A real headless browser against the fake deck server; the fingers are touch events sent through the browser.
const assert = require('node:assert');
const fs = require('node:fs');
const path = require('node:path');
const { fakeDeck, launchBrowser, findBrowser, sleep } = require('./harness.cjs');

const DIST = path.join(__dirname, '..', 'dist', 'index.html');
const SECTIONS = ['apps', 'windows', 'sound', 'pc', 'power'];
const SIZE = { landscape: [836, 387], portrait: [411, 914] };
const other = (orientation) => (orientation === 'landscape' ? 'portrait' : 'landscape');
// the pager has been still this long: whatever the rotation or the slide set in motion is over
const QUIET_MS = 700;

// Runs before the page's own scripts, so on a rotation it sees what the person saw before the panel reacted to it
const RECORDER = `(() => {
  const landscape = matchMedia('(orientation: landscape)');
  // along: where the pager is along its axis, in screens (2.5: between the 3rd and 4th page); turnedAt: where it was when the screen turned
  const record = { rotations: 0, rotatedAt: 0, movedAt: 0, selected: null, along: 0, turnedAt: 0, landscape: landscape.matches, touched: null };
  window.__rotation = record;
  document.addEventListener('scroll', (event) => {
    const pager = event.target;
    if (pager.id !== 'pager') return;
    record.movedAt = performance.now();
    // once the screen has turned the old position is gone: what the browser reports then does not count
    if (landscape.matches === record.landscape) record.along = record.landscape ? pager.scrollTop / pager.getBoundingClientRect().height : pager.scrollLeft / pager.clientWidth;
  }, { capture: true, passive: true });
  // what the last finger came down on, for the failure messages
  document.addEventListener('touchstart', (event) => {
    const tab = event.target.closest?.('#tabs .tab');
    record.touched = tab ? 'tab ' + tab.dataset.section : 'page ' + event.target.closest?.('.page')?.dataset.section;
  }, { capture: true, passive: true });
  landscape.addEventListener('change', () => {
    record.rotations += 1;
    record.rotatedAt = performance.now();
    record.landscape = landscape.matches;
    record.turnedAt = record.along;
    record.selected = document.querySelector('#tabs .tab[aria-selected="true"]')?.dataset.section ?? null;
  });
})()`;

const SELECTED = `document.querySelector('#tabs .tab[aria-selected="true"]').dataset.section`;
// where the pager is along the axis of the orientation, in screens; a whole number: it rests on a page
const ALONG = `(() => { const p = document.getElementById('pager'); return matchMedia('(orientation: landscape)').matches ? p.scrollTop / p.getBoundingClientRect().height : p.scrollLeft / p.clientWidth; })()`;
const BETWEEN_PAGES = 0.005;
const WHERE = `(() => {
  const pager = document.getElementById('pager');
  const box = pager.getBoundingClientRect();
  return { section: ${SELECTED}, snap: getComputedStyle(pager).scrollSnapType.slice(0, 1), left: pager.scrollLeft, top: pager.scrollTop, width: pager.clientWidth, height: box.height, touched: window.__rotation.touched };
})()`;

let passed = 0;
const test = async (name, fn) => { await fn(); passed += 1; console.log(`ok     ${name}`); };

(async () => {
  if (!findBrowser()) { console.log('skipped (no Chrome, Brave or Edge found; set CHROME_PATH)'); return; }
  if (!fs.existsSync(DIST)) { console.log('skipped (web/dist is not built: npm run build)'); return; }

  const deck = await fakeDeck();
  const browser = await launchBrowser({ width: SIZE.landscape[0], height: SIZE.landscape[1] });
  try {
    const page = await browser.open(`${deck.url}/`, { script: RECORDER });
    await page.waitFor(`document.querySelectorAll('#tabs .tab').length === 5 && document.querySelectorAll('.tile[data-key]').length >= 6`, 'the keys');
    await page.waitFor(`document.body.dataset.state === 'online'`, 'online', 9000);

    // Quiet is not enough: a busy machine can leave a slide without a scroll event for seconds, halfway. Standing still is also on a page.
    const still = () => page.waitFor(`performance.now() - Math.max(window.__rotation.movedAt, window.__rotation.rotatedAt) > ${QUIET_MS} && Math.abs(${ALONG} - Math.round(${ALONG})) < ${BETWEEN_PAGES}`, 'the pager to stand still on a page', 20000);
    const selected = (section, what) => page.waitFor(`${SELECTED} === '${section}'`, what, 6000);

    /** turns the screen and returns once the page has heard of it */
    const turn = async (orientation) => {
      const before = await page.eval('window.__rotation.rotations');
      await page.setViewport(...SIZE[orientation]);
      await page.waitFor(`window.__rotation.rotations > ${before}`, `the turn to ${orientation}`);
    };

    /** the tab is lit and its page fills the screen, on the axis of this orientation */
    const assertOn = async (section, orientation, context) => {
      const now = await page.eval(WHERE);
      const message = `${context}: expected ${section} in ${orientation}, got ${JSON.stringify(now)}`;
      const index = SECTIONS.indexOf(section);
      assert.strictEqual(now.section, section, message);
      assert.strictEqual(now.snap, orientation === 'landscape' ? 'y' : 'x', message);
      const [along, across, size] = orientation === 'landscape' ? [now.top, now.left, now.height] : [now.left, now.top, now.width];
      assert.ok(Math.abs(along - index * size) <= 2 && across === 0, message);
    };

    /** for a move that is expected: gives the pager the time to get to the tab, then to stand still, and checks it is there */
    const arrivesOn = async (section, orientation, context) => {
      // if it never gets there, the check below says where it is instead
      await page.waitFor(`Math.abs(${ALONG} - ${SECTIONS.indexOf(section)}) < ${BETWEEN_PAGES}`, `the pager to get to ${section}`, 15000).catch(() => {});
      await still().catch(() => {});
      await assertOn(section, orientation, context);
    };

    /** starts from rest on a tab, in an orientation */
    const settleOn = async (section, orientation) => {
      if ((await page.eval(`matchMedia('(orientation: landscape)').matches`)) !== (orientation === 'landscape')) await turn(orientation);
      await still();
      await page.eval(`document.querySelector('#tabs .tab[data-section="${section}"]').click()`);
      await selected(section, `the ${section} tab`);
      await arrivesOn(section, orientation, 'before the case');
    };

    // Whether this browser animates a slide at all. Chrome slides instantly where the system has animations off (a CI runner, for one): there
    // is no slide for a turn to land in, so the cases that need one say so instead of failing.
    const slidesAreAnimated = await page.eval(`new Promise((resolve) => {
      const pager = document.getElementById('pager');
      const vertical = matchMedia('(orientation: landscape)').matches;
      const size = vertical ? pager.getBoundingClientRect().height : pager.clientWidth;
      let between = 0;
      const onScroll = () => { const at = (vertical ? pager.scrollTop : pager.scrollLeft) / size; if (Math.abs(at - Math.round(at)) > 0.02) between += 1; };
      pager.addEventListener('scroll', onScroll);
      pager.scrollTo(vertical ? { top: 4 * size, behavior: 'smooth' } : { left: 4 * size, behavior: 'smooth' });
      setTimeout(() => { pager.removeEventListener('scroll', onScroll); resolve(between > 0); }, 1500);
    })`);
    if (!slidesAreAnimated) console.log('       this browser slides instantly here: the cases that turn the screen during a slide are not checked');
    await settleOn('apps', 'landscape');
    /** a case that needs a slide under way: fails when none was caught, unless there are no slides to catch */
    const caught = (count, what) => assert.ok(count > 0 || !slidesAreAnimated, what);

    const pagerBox = () => page.eval(`(() => { const r = document.getElementById('pager').getBoundingClientRect(); return { left: r.left, top: r.top, width: r.width, height: r.height }; })()`);

    /** a finger moves in a straight line, in `steps` moves `ms` apart; `lift` ends the touch */
    const finger = async (from, to, steps, ms) => {
      await page.touch('touchStart', from.x, from.y);
      for (let step = 1; step <= steps; step += 1) {
        await page.touch('touchMove', from.x + ((to.x - from.x) * step) / steps, from.y + ((to.y - from.y) * step) / steps);
        await sleep(ms);
      }
      return { lift: () => page.touch('touchEnd', to.x, to.y) };
    };

    /** a finger drags the pager from one tab towards its neighbour, past half of the screen */
    const drag = async (from, to, orientation) => {
      const box = await pagerBox();
      const forward = SECTIONS.indexOf(to) > SECTIONS.indexOf(from) ? 1 : -1;
      const vertical = orientation === 'landscape';
      const length = (vertical ? box.height : box.width) * 0.65;
      // along the padding of the page, where there is nothing to press or to scroll
      const start = vertical
        ? { x: box.left + 6, y: box.top + box.height * (forward > 0 ? 0.85 : 0.15) }
        : { x: box.left + box.width * (forward > 0 ? 0.85 : 0.15), y: box.top + 4 };
      const end = vertical ? { x: start.x, y: start.y - forward * length } : { x: start.x - forward * length, y: start.y };
      return finger(start, end, 10, 25);
    };

    /** a whole drag at 55 degrees from the pager's axis, towards the next page (1) or the previous one (-1) */
    const dragAtAnAngle = async (forward, orientation) => {
      const box = await pagerBox();
      const vertical = orientation === 'landscape';
      const along = (vertical ? box.height : box.width) * 0.6;
      const across = along * Math.tan((55 * Math.PI) / 180);
      // in landscape the finger goes leftwards: rightwards is the browser's Back
      const start = vertical
        ? { x: box.left + box.width - 40, y: box.top + box.height * (forward > 0 ? 0.85 : 0.15) }
        : { x: box.left + (forward > 0 ? box.width - 40 : 40), y: box.top + 6 };
      const end = vertical ? { x: start.x - across, y: start.y - forward * along } : { x: start.x - forward * along, y: start.y + across };
      await (await finger(start, end, 8, 16)).lift();
    };

    // Landscape: every tab as the destination of a finger swipe (the first from the one after it, the others from the one before).
    // Portrait: Som and Energia scroll as a whole and do not hand a sideways swipe to the pager (Chromium 158), so no swipe starts on
    // them; that leaves no finger route into PC, which the tab slides above cover.
    const SWIPES = {
      landscape: SECTIONS.map((to, index) => ({ from: SECTIONS[index === 0 ? 1 : index - 1], to })),
      portrait: [['windows', 'apps'], ['apps', 'windows'], ['windows', 'sound'], ['pc', 'sound'], ['pc', 'power']].map(([from, to]) => ({ from, to })),
    };

    // What a person (or the PC) does the moment the screen turns while the pager is still gliding after a finger swipe. `wait`: ms from
    // the swiped tab lighting up to the turn. Without the fix the unfinished glide then takes the pager away from where each one leads.
    const AFTER_A_GLIDE = {
      landscape: [
        { swipe: ['windows', 'sound'], wait: 50, what: 'a touch that does not drag', lands: 'sound', act: 'touch' },
        { swipe: ['apps', 'windows'], wait: 100, what: 'a tab', lands: 'pc', act: 'tab' },
        { swipe: ['apps', 'windows'], wait: 100, what: 'a drag at an angle', lands: 'sound', act: 'forward' },
        { swipe: ['pc', 'sound'], wait: 50, what: 'a webhook', lands: 'power', act: 'webhook' },
      ],
      portrait: [
        { swipe: ['windows', 'sound'], wait: 50, what: 'a touch that does not drag', lands: 'sound', act: 'touch' },
        { swipe: ['windows', 'apps'], wait: 50, what: 'a tab', lands: 'pc', act: 'tab' },
        { swipe: ['windows', 'apps'], wait: 50, what: 'a drag at an angle', lands: 'windows', act: 'forward' },
        { swipe: ['windows', 'sound'], wait: 50, what: 'a webhook', lands: 'power', act: 'webhook' },
      ],
    };

    // Tabs that a drag at an angle leaves, in each orientation (on the others the content under the finger keeps it)
    const AT_AN_ANGLE = {
      landscape: [['pc', -1, 'sound'], ['power', -1, 'pc'], ['apps', 1, 'windows']],
      portrait: [['windows', -1, 'apps'], ['windows', 1, 'sound'], ['pc', 1, 'power']],
    };
    // and two such drags one after the other
    const IN_A_ROW = {
      landscape: { from: 'pc', drags: [[-1, 'sound'], [-1, 'windows']] },
      portrait: { from: 'apps', drags: [[1, 'windows'], [1, 'sound']] },
    };

    for (const orientation of ['landscape', 'portrait']) {
      const turned = other(orientation);

      await test(`at rest, every tab stays through ${orientation} > ${turned} > ${orientation}`, async () => {
        for (const section of SECTIONS) {
          await settleOn(section, orientation);
          for (const next of [turned, orientation]) {
            await turn(next);
            await still();
            await assertOn(section, next, 'at rest');
          }
        }
      });

      await test(`turning ${orientation} > ${turned} while a tab slides ends on the tab asked for, and so does turning back`, async () => {
        let underWay = 0;
        for (const [index, section] of SECTIONS.entries()) {
          // from the far end, so the slide crosses other pages
          await settleOn(index < 2 ? 'power' : 'apps', orientation);
          // taps the tab and returns as soon as the pager starts to move
          await page.eval(`new Promise((resolve, reject) => {
            setTimeout(() => reject(new Error('the slide did not start')), 6000);
            document.getElementById('pager').addEventListener('scroll', () => resolve(true), { once: true });
            document.querySelector('#tabs .tab[data-section="${section}"]').click();
          })`);
          await turn(turned);
          if (Math.abs((await page.eval('window.__rotation.turnedAt')) - index) > 0.01) underWay += 1;
          await still();
          await assertOn(section, turned, 'turned during a tab slide');
          await turn(orientation);
          await still();
          await assertOn(section, orientation, 'turned back');
        }
        console.log(`       ${underWay} of ${SECTIONS.length} turns landed before the slide had arrived`);
        // a stalled machine can let one slide arrive first; all of them would mean the case tests nothing
        caught(underWay, 'no turn landed during a slide');
      });

      await test(`turning ${orientation} > ${turned} while the pager still glides after a finger swipe keeps the tab that was lit`, async () => {
        // the glide lasts a few hundred ms; where in it the turn lands decides what the browser does next, so several moments
        let turns = 0;
        let gliding = 0;
        for (const delay of [0, 90, 200]) {
          for (const { from, to } of SWIPES[orientation]) {
            await settleOn(from, orientation);
            await (await drag(from, to, orientation)).lift();
            await selected(to, `the swipe from ${from} to ${to}`);
            await sleep(delay);
            await turn(turned);
            assert.strictEqual(await page.eval('window.__rotation.selected'), to);
            turns += 1;
            const at = await page.eval('window.__rotation.turnedAt');
            if (Math.abs(at - Math.round(at)) > BETWEEN_PAGES) gliding += 1;
            await still();
            await assertOn(to, turned, `swipe ${from} > ${to}, turned ${delay} ms after the tab lit`);
          }
        }
        console.log(`       ${gliding} of ${turns} turns landed while the pager was still between two pages`);
        caught(gliding, 'no turn landed during a glide');
      });

      await test(`turning ${orientation} > ${turned} with the finger still down keeps the tab that was lit, also after it lifts`, async () => {
        for (const { from, to } of SWIPES[orientation]) {
          await settleOn(from, orientation);
          const held = await drag(from, to, orientation);
          await selected(to, `the drag from ${from} to ${to}`);
          await turn(turned);
          await still();
          await assertOn(to, turned, 'finger down');
          await held.lift();
          await still();
          await assertOn(to, turned, 'finger lifted');
        }
      });

      await test(`turning ${orientation} > ${turned} during a glide, what comes at once is followed: a touch, a tab, a drag, a webhook`, async () => {
        for (const { swipe: [from, to], wait, what, lands, act } of AFTER_A_GLIDE[orientation]) {
          await settleOn(from, orientation);
          await (await drag(from, to, orientation)).lift();
          await selected(to, `the swipe from ${from} to ${to}`);
          await sleep(wait);
          await turn(turned);
          if (act === 'tab') await page.tap(`#tabs .tab[data-section="${lands}"]`);
          else if (act === 'forward') await dragAtAnAngle(1, turned);
          else if (act === 'webhook') deck.model.pushPanel('goto', { page: lands });
          else {
            // on the margin of the page, far enough from the rail: nearer, the browser gives the tap to the tab beside it
            const box = await pagerBox();
            await page.touch('touchStart', box.left + 90, box.top + 5);
            await sleep(40);
            await page.touch('touchEnd', box.left + 90, box.top + 5);
          }
          await arrivesOn(lands, turned, `swipe ${from} > ${to}, turn, then ${what}`);
        }
      });

      await test(`right after turning ${orientation} > ${turned} a drag at an angle goes to the neighbour, one after the other too`, async () => {
        for (const [index, [from, forward, lands]] of AT_AN_ANGLE[turned].entries()) {
          await settleOn(from, orientation);
          await turn(turned);
          await sleep(index * 60);
          await dragAtAnAngle(forward, turned);
          await arrivesOn(lands, turned, `from ${from}, a drag at an angle ${index * 60} ms after the turn`);
        }
        const { from, drags } = IN_A_ROW[turned];
        await settleOn(from, orientation);
        await turn(turned);
        for (const [forward, lands] of drags) {
          await dragAtAnAngle(forward, turned);
          await arrivesOn(lands, turned, `drags in a row from ${from}`);
        }
      });

      await test(`right after turning ${orientation} > ${turned} the person is in charge: a tab and a swipe still move the pager`, async () => {
        // a tab tapped while the glide the turn interrupted may still be running
        await settleOn('apps', orientation);
        await (await drag('apps', 'windows', orientation)).lift();
        await selected('windows', 'the swipe');
        await turn(turned);
        await page.tap('#tabs .tab[data-section="pc"]');
        await arrivesOn('pc', turned, 'tab right after the turn');
        // and a swipe right after a turn
        await settleOn('windows', orientation);
        await turn(turned);
        await (await drag('windows', 'sound', turned)).lift();
        await arrivesOn('sound', turned, 'swipe right after the turn');
      });

      // The panel restores the page once and then leaves the pager alone: nothing watches it, nothing undoes what moves it
      await test(`right after turning to ${turned}, a move without a touch (a screen reader, a script) is followed`, async () => {
        await settleOn('sound', orientation);
        await turn(turned);
        await page.eval(`(() => { const p = document.getElementById('pager'); p.scrollTo(matchMedia('(orientation: landscape)').matches ? { top: 3 * p.getBoundingClientRect().height, behavior: 'instant' } : { left: 3 * p.clientWidth, behavior: 'instant' }); })()`);
        await arrivesOn('pc', turned, 'a script right after the turn');
      });
    }

    assert.deepStrictEqual(page.errors, []);
  } finally {
    browser.close();
    deck.close();
  }
  console.log(`${passed} passed`);
  process.exit(0); // the page's open event stream would keep the fake server (and so the process) alive
})().catch((err) => {
  console.error(err);
  process.exit(1);
});
