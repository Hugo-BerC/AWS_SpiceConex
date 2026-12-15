// B2 phase 2 window smoke: attach to the real WebView2 window (demo mode, DevTools port 9222) and
// run a connectivity check with mixed results: plan, review, execute, monitor to a terminal state,
// read the results table. Reads #root and every uncaught exception, saves screenshots, and fails on
// any uncaught exception or console error. No AWS and no credentials: the app runs the demo
// composition (fakes only).
//
// Launch (local diagnosis only, the debug flag is not shipped):
//   $env:SPICECONEX_DEMO='1'; $env:WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS='--remote-debugging-port=9222'
//   Start-Process target\debug\app.exe
//   node tests/smoke/window-connectivity.mjs <screenshot dir>
import { createRequire } from 'node:module';
import { mkdirSync } from 'node:fs';
import { join, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';
const root = resolve(fileURLToPath(new URL('../..', import.meta.url)));
const { chromium } = createRequire(join(root, 'ui', 'package.json'))('playwright');
const outDir = resolve(process.argv[2] ?? join(root, 'docs', 'design', 'connectivity-preset'));
mkdirSync(outDir, { recursive: true });
const browser = await chromium.connectOverCDP('http://127.0.0.1:9222');
const page = browser.contexts()[0].pages()[0];
const errors = [];
page.on('pageerror', (e) => errors.push(`pageerror: ${e.message}`));
page.on('console', (m) => {
  if (m.type() === 'error') errors.push(`console.error: ${m.text()}`);
});
const log = [];
const step = (t) => log.push(t);
const shot = async (name) => {
  await page.screenshot({ path: join(outDir, `real-window-${name}.png`) });
  step(`screenshot ${name}`);
};
const nav = (name) =>
  page.getByRole('navigation', { name: 'Screens' }).getByRole('button', { name, exact: true }).click();
const assert = (c, t) => {
  if (!c) throw new Error(t);
};
let ok = false;
let rootText = '';
try {
  await page.reload({ waitUntil: 'load' });
  await page.getByRole('navigation', { name: 'Screens' }).waitFor({ timeout: 20000 });
  assert(await page.evaluate(() => Object.isFrozen(Object.prototype)), 'Object.prototype is frozen in the real window');
  await page.getByRole('status').filter({ hasText: 'DEMO MODE' }).waitFor({ timeout: 5000 });
  await page.getByRole('combobox', { name: 'Region' }).fill('us-east-1');
  await page.getByRole('button', { name: 'Select context' }).click();
  await page.getByTestId('ctx-account').filter({ hasText: '123456789012' }).waitFor({ timeout: 20000 });
  await nav('Fleet');
  await page.getByRole('button', { name: 'Load fleet' }).click();
  await page.getByText(/^1000 nodes, \d+ SSM calls$/).waitFor({ timeout: 30000 });
  const ready = await page.evaluate(() =>
    [...document.querySelectorAll('section[aria-label="Fleet"] tbody tr')]
      .filter((r) => r.querySelector('input[type=checkbox]') && /Ready/.test(r.innerText))
      .slice(0, 3)
      .map((r) => r.querySelector('td.id')?.textContent ?? ''),
  );
  assert(ready.length === 3 && ready.every((id) => id !== ''), 'three ready nodes found');
  await nav('Commands');
  await page.getByRole('button', { name: 'Turn on for this context' }).click();
  await page.getByText(/Execute mode: ON/).waitFor({ timeout: 5000 });
  await page.getByRole('radio', { name: 'Connectivity check' }).check();
  for (const id of ready) await page.getByLabel(`Target ${id}`).check();
  const rows = [
    ['db.internal.example', '5432'],
    ['10.0.0.5', '443'],
    ['cache.internal.example', '6379'],
    ['api.internal.example', '8080'],
    ['10.0.4.12', '22'],
  ];
  for (let i = 1; i < rows.length; i += 1) await page.getByRole('button', { name: 'Add row' }).click();
  for (const [i, [host, port]] of rows.entries()) {
    await page.getByLabel(`Host, row ${i + 1}`).fill(host);
    await page.getByLabel(`Port, row ${i + 1}`).fill(port);
  }
  await shot('connectivity-form');
  await page.getByRole('button', { name: 'Create plan' }).click();
  const review = page.getByRole('region', { name: /^Review plan/ });
  await review.waitFor({ timeout: 10000 });
  const text = await review.innerText();
  for (const part of ['connectivity-linux-v1', 'Fixed script. It cannot be edited.', 'db.internal.example', '10.0.4.12']) {
    assert(text.includes(part), `review shows ${part}`);
  }
  assert((await review.getByRole('button', { name: /^Execute/ }).count()) === 1, 'one Execute button');
  assert((await review.locator('input, textarea, select').count()) === 0, 'no input on the review');
  assert((await page.getByRole('dialog').count()) === 0, 'no dialog on the review');
  await shot('connectivity-review');
  await review.getByRole('button', { name: 'Execute on 3 nodes' }).click();
  assert((await page.getByRole('dialog').count()) === 0, 'no dialog after Execute');
  const run = page.getByRole('region', { name: /^Run / });
  await run.waitFor({ timeout: 10000 });
  await shot('connectivity-monitor-sent');
  await run.getByText('Finished: Success').waitFor({ timeout: 60000 });
  const results = run.getByRole('region', { name: 'Connectivity results' });
  await results.getByRole('table').waitFor({ timeout: 10000 });
  await page.getByText(/^Results ready:/).waitFor({ state: 'attached', timeout: 10000 });
  await results.getByText(/Tool missing: none of nc, ncat or \/dev\/tcp/).waitFor({ timeout: 5000 });
  const cells = await results
    .locator('tbody tr')
    .evaluateAll((trs) => trs.map((tr) => [...tr.querySelectorAll('td')].map((td) => (td.textContent ?? '').trim().split(' ')[0])));
  step(`cells ${JSON.stringify(cells)}`);
  const col = (n) => cells.map((r) => r[n]);
  assert(JSON.stringify(col(0)) === JSON.stringify(['OK', 'REFUSED', 'TIMEOUT', 'UNREACHABLE', 'UNKNOWN']), 'node 1 mixed results');
  assert(JSON.stringify(col(1)) === JSON.stringify(Array(5).fill('OK')), 'node 2 all OK');
  assert(JSON.stringify(col(2)) === JSON.stringify(Array(5).fill('NO_RESULT')), 'node 3 tool missing');
  step(`live ${await page.getByText(/^Results ready:/).first().innerText()}`);
  await results.scrollIntoViewIfNeeded();
  await shot('connectivity-results');
  await results.locator('details').first().locator('summary').click();
  await shot('connectivity-results-raw-output');
  rootText = (await page.locator('#root').innerText()).slice(0, 160);
  step(`root children ${await page.locator('#root').evaluate((r) => r.children.length)}`);
  // Grid Glow results, to see the chips in the neon theme.
  await nav('Settings');
  await page.locator('input[name=theme][value="grid-glow"]').check();
  await nav('Commands');
  await page.getByRole('region', { name: /^Run / }).getByRole('region', { name: 'Connectivity results' }).waitFor({ timeout: 5000 });
  await shot('connectivity-results-grid-glow');
  await nav('Settings');
  await page.locator('input[name=theme][value="standard"]').check();
  await nav('Commands');
  await page.getByRole('button', { name: 'Discard run' }).click();
  await page.getByRole('radio', { name: 'Custom command' }).check();
  await page.waitForTimeout(500);
  ok = errors.length === 0;
} catch (e) {
  errors.push(`script: ${e instanceof Error ? e.message : String(e)}`);
  await page.screenshot({ path: join(outDir, 'real-window-FAILED.png') }).catch(() => {});
}
console.log(JSON.stringify({ ok, rootTextHead: rootText, steps: log, uncaughtExceptions: errors }, null, 1));
await browser.close();
process.exit(ok ? 0 : 1);
