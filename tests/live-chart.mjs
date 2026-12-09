// Run with: node --test tests/live-chart.mjs
// Exercise the actual inline chart code with a minimal DOM, without a browser.
import { readFileSync } from 'node:fs';
import { runInNewContext } from 'node:vm';
import { test } from 'node:test';
import assert from 'node:assert/strict';

const html = readFileSync(new URL('../src/report.html', import.meta.url), 'utf8');
const source = html.split('<script>')[1].split('</script>')[0]
  .replace('"__RANGES__"', '[{"key":"today"}]');
function draw(throttle, log = false, pts = []) {
  const nodes = new Map();
  const getElementById = id => {
    if (!nodes.has(id)) nodes.set(id, {
      clientWidth: 290, clientHeight: 60, innerHTML: '',
      previousElementSibling: { innerHTML: '' }, setAttribute() {},
    });
    return nodes.get(id);
  };
  const result = runInNewContext(source + `
    THROTTLE = ${JSON.stringify(throttle)};
    LOG = ${log};
    LIVE = { now: 1000, secs: 180, k: 'mobile', pts: ${JSON.stringify(pts)} };
    drawLive();
    ({ svg: el('live').innerHTML, badgeHidden: el('throttle').hidden,
       capY: liveCaps(THROTTLE).map(c => liveChart.y(c.rate)),
       peakY: liveChart.y(700000) });
  `, { window: { parent: {} }, parent: { postMessage() {} }, document: { getElementById } });
  assert.doesNotMatch(result.svg, /NaN|Infinity/);
  return result;
}

test('equal 4 Mbit/s limits share a 500 KB/s line in either scale, even idle', () => {
  for (const log of [false, true]) {
    const r = draw({down: 4000, up: 4000}, log);
    assert.equal((r.svg.match(/class="cap-line"/g) || []).length, 1);
    assert.match(r.svg, /↓↑ cap 500 KB\/s/);
    assert.equal(r.badgeHidden, false);
    assert.ok(r.capY.every(y => y > 3 && y < 59));
  }
});

test('distinct limits get separate labels, including nearly equal caps', () => {
  for (const up of [1000, 3999]) {
    const r = draw({down: 4000, up});
    assert.equal((r.svg.match(/class="cap-line"/g) || []).length, 2);
    assert.match(r.svg, /↓ cap 500 KB\/s/);
    assert.match(r.svg, /↑ cap/);
    assert.match(r.svg, /text-anchor="start"/);
    assert.match(r.svg, /text-anchor="end"/);
  }
});

test('unlimited, latency-only, and disabled throttling do not draw false caps', () => {
  assert.equal((draw({down: 0, up: 1000}).svg.match(/class="cap-line"/g) || []).length, 1);
  assert.doesNotMatch(draw({down: 0, up: 0, latency: 20}).svg, /class="cap-line"/);
  const off = draw(null);
  assert.doesNotMatch(off.svg, /class="cap-line"/);
  assert.equal(off.badgeHidden, true);
});

test('above-cap traffic stays visible in linear and logarithmic scales', () => {
  for (const log of [false, true]) {
    const r = draw({down: 4000, up: 4000}, log, [[1000, 2, 1400000, 20000, 'mobile']]);
    assert.ok(r.peakY >= 0 && r.peakY < r.capY[0]);
    assert.match(r.svg, /class="line"/);
  }
});
