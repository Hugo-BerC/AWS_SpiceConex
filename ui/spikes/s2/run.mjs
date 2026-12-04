// Spike S2: xterm.js DOM renderer under a 10 MB synthetic log stream.
// Windows: system msedge (WebView2 is Chromium). Elsewhere: playwright webkit (WKWebView / WebKitGTK proxy).
import { createRequire } from 'node:module';
import { dirname, join } from 'node:path';
import { chromium, webkit } from 'playwright';

const require = createRequire(import.meta.url);
const xtermJs = require.resolve('@xterm/xterm/lib/xterm.js');
const xtermCss = join(dirname(xtermJs), '..', 'css', 'xterm.css');

const TOTAL_BYTES = 10 * 1024 * 1024;
const CHUNK_BYTES = 64 * 1024;
const MIN_MB_S = 1;

const browserType = process.platform === 'win32' ? chromium : webkit;
const launchOpts = process.platform === 'win32' ? { channel: 'msedge' } : {};

const browser = await browserType.launch(launchOpts);
let exitCode = 1;
try {
  const page = await browser.newPage();
  await page.setContent('<div id="t" style="width:900px;height:500px"></div>');
  await page.addStyleTag({ path: xtermCss });
  await page.addScriptTag({ path: xtermJs });
  const result = await page.evaluate(
    async ({ total, chunk }) => {
      // xterm 6 has no canvas renderer; without an addon the DOM renderer is used.
      const term = new window.Terminal({ rows: 30, cols: 120, scrollback: 1000 });
      term.open(document.getElementById('t'));
      const line = 'INFO 2026-01-01T00:00:00Z request id=0123456789abcdef status=200 path=/api/v1/items\r\n';
      let block = '';
      while (block.length < chunk) block += line;
      block = block.slice(0, chunk);
      const start = performance.now();
      let sent = 0;
      while (sent < total) {
        await new Promise((resolve) => term.write(block, resolve));
        sent += block.length;
      }
      await new Promise((resolve) => term.write('SPIKE-S2-END\r\n', resolve));
      const ms = performance.now() - start;
      const text = term.buffer.active.getLine(term.buffer.active.length - 2)?.translateToString(true) ?? '';
      return { ms, sent, rows: term.buffer.active.length, domRows: document.querySelectorAll('.xterm-rows > div').length, text };
    },
    { total: TOTAL_BYTES, chunk: CHUNK_BYTES },
  );
  const mbs = result.sent / 1024 / 1024 / (result.ms / 1000);
  const pass = result.text.includes('SPIKE-S2-END') && result.domRows > 0 && mbs >= MIN_MB_S;
  console.log(
    `S2 renderer=DOM browser=${process.platform === 'win32' ? 'msedge' : 'webkit'} bytes=${result.sent} ms=${result.ms.toFixed(0)} throughput=${mbs.toFixed(2)} MB/s domRows=${result.domRows}`,
  );
  console.log(`S2 ${pass ? 'PASS' : 'FAIL'} (threshold ${MIN_MB_S} MB/s)`);
  exitCode = pass ? 0 : 1;
} finally {
  await browser.close();
}
process.exit(exitCode);

