// Shared helpers for Kiro hook scripts. No dependencies. Node 18+.
import fs from 'node:fs';
import path from 'node:path';
import { fileURLToPath } from 'node:url';

export const SCRIPT_DIR = path.dirname(fileURLToPath(import.meta.url));
export const ROOT = path.resolve(SCRIPT_DIR, '..', '..', '..');
export const RUN_DIR = path.join(ROOT, '.kiro', 'run');

export function readStdin() {
  try {
    const raw = fs.readFileSync(0, 'utf8');
    return raw.trim() ? JSON.parse(raw) : {};
  } catch {
    return {};
  }
}

// Tracing is off unless .kiro/run/trace.on exists. The log is capped at 256 KiB.
export function trace(hook, info) {
  try {
    if (!fs.existsSync(path.join(RUN_DIR, 'trace.on'))) return;
    const file = path.join(RUN_DIR, 'hook-trace.log');
    if (fs.existsSync(file) && fs.statSync(file).size > 256 * 1024) fs.truncateSync(file, 0);
    fs.appendFileSync(file, `${new Date().toISOString()} ${hook} ${JSON.stringify(info)}\n`);
  } catch {
    /* tracing must never break a hook */
  }
}

export function norm(p) {
  return String(p || '').replace(/\\/g, '/');
}