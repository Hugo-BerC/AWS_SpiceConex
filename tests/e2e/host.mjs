// Driver side of the stdio demo host (crates/app/examples/e2e_host.rs, ADR-0012).
import { spawn } from 'node:child_process';
import { existsSync } from 'node:fs';
import { createInterface } from 'node:readline';

/** argv of the host program, optionally wrapped by the Linux no-network harness (B54). */
export function hostArgv({ root, binary, dataDir, wrapper }) {
  const host = [binary, '--demo', '--data-dir', dataDir];
  if (wrapper === 'no-network') return [process.execPath, `${root}/scripts/run-no-network.mjs`, ...host];
  if (wrapper !== undefined && wrapper !== null) throw new Error(`unknown host wrapper: ${wrapper}`);
  return host;
}

export function hostBinary(root) {
  const exe = process.platform === 'win32' ? 'e2e_host.exe' : 'e2e_host';
  const dir = process.env.CARGO_TARGET_DIR ?? `${root}/target`;
  const path = `${dir}/debug/examples/${exe}`;
  if (!existsSync(path)) throw new Error(`host binary missing: ${path} (cargo build -p app --example e2e_host)`);
  return path;
}

export class Host {
  constructor(argv) {
    this.events = [];
    this.lastRuns = [];
    this.pending = new Map();
    this.nextId = 1;
    this.sink = null; // (event, payload) => Promise, set once a page exists
    this.queue = Promise.resolve();
    this.exited = new Promise((resolve) => {
      this.child = spawn(argv[0], argv.slice(1), {
        stdio: ['pipe', 'pipe', 'pipe'],
        shell: false,
        // Nothing from the caller's environment is needed. No credential variable is passed.
        env: { PATH: process.env.PATH ?? '', SPICECONEX_DEMO: '1', SystemRoot: process.env.SystemRoot ?? '', LOCALAPPDATA: process.env.LOCALAPPDATA ?? '', USERPROFILE: process.env.USERPROFILE ?? '', HOME: process.env.HOME ?? '', TMPDIR: process.env.TMPDIR ?? '', TEMP: process.env.TEMP ?? '' },
      });
      this.child.on('exit', (code) => resolve(code));
    });
    this.stderr = '';
    this.child.stderr.on('data', (d) => (this.stderr += String(d).slice(0, 4000)));
    this.ready = new Promise((resolve, reject) => {
      this.onReady = resolve;
      this.child.on('exit', (code) => reject(new Error(`host exited early (${code}): ${this.stderr}`)));
    });
    createInterface({ input: this.child.stdout }).on('line', (line) => this.onLine(line));
  }

  onLine(line) {
    let msg;
    try {
      msg = JSON.parse(line);
    } catch {
      return;
    }
    if (msg.event !== undefined) {
      this.events.push(msg);
      if (msg.event === 'ready') this.onReady();
      if (msg.event === 'run_state_changed') this.lastRuns = msg.payload;
      // Keep the order of the host: an event reaches the page before a later reply.
      this.queue = this.queue.then(() => this.sink?.(msg.event, msg.payload)).catch(() => {});
      return;
    }
    const waiter = this.pending.get(msg.id);
    if (waiter === undefined) return;
    this.pending.delete(msg.id);
    this.queue = this.queue.then(() => waiter(msg));
  }

  call(cmd, args = {}) {
    return this.request({ cmd, args });
  }

  op(op) {
    return this.request({ op });
  }

  request(body) {
    const id = this.nextId++;
    return new Promise((resolve) => {
      this.pending.set(id, resolve);
      this.child.stdin.write(`${JSON.stringify({ id, ...body })}\n`);
    });
  }

  async waitEvent(name, timeoutMs, from = 0) {
    const end = Date.now() + timeoutMs;
    while (Date.now() < end) {
      const hit = this.events.slice(from).find((e) => e.event === name);
      if (hit !== undefined) return hit;
      await new Promise((r) => setTimeout(r, 50));
    }
    throw new Error(`host event ${name} not seen within ${timeoutMs} ms`);
  }

  /** Close stdin (the host stops its runs and exits) and wait, killing it after `ms`. */
  async close(ms = 15000) {
    this.child.stdin.end();
    const timer = setTimeout(() => this.child.kill(), ms);
    await this.exited;
    clearTimeout(timer);
  }
}
