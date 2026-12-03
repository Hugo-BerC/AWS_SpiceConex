// Stop hook. Stops only processes that an agent registered in .kiro/run/*.pid.json with scope "turn".
// Record format: {"pid":123,"match":"text that must appear in the live command line","scope":"turn","startedAt":"ISO"}
// A process is killed only when its live command line still contains "match". Never kills by name or port.
import fs from 'node:fs';
import path from 'node:path';
import { spawnSync } from 'node:child_process';
import { RUN_DIR, trace } from './lib.mjs';

trace('cleanup-processes', { invoked: true });
if (!fs.existsSync(RUN_DIR)) process.exit(0);
const files = fs.readdirSync(RUN_DIR).filter((f) => f.endsWith('.pid.json'));
if (files.length === 0) process.exit(0);

function commandLine(pid) {
  if (process.platform === 'win32') {
    const r = spawnSync('powershell', ['-NoProfile', '-NonInteractive', '-Command', `(Get-CimInstance Win32_Process -Filter "ProcessId=${Number(pid)}").CommandLine`], { encoding: 'utf8', timeout: 10000, windowsHide: true });
    return r.status === 0 ? r.stdout.trim() : '';
  }
  const r = spawnSync('ps', ['-p', String(Number(pid)), '-o', 'args='], { encoding: 'utf8', timeout: 5000 });
  return r.status === 0 ? r.stdout.trim() : '';
}
function kill(pid) {
  if (process.platform === 'win32') spawnSync('taskkill', ['/PID', String(Number(pid)), '/T', '/F'], { windowsHide: true, timeout: 10000 });
  else { try { process.kill(Number(pid), 'SIGTERM'); } catch { /* already gone */ } }
}

const report = [];
for (const f of files) {
  const p = path.join(RUN_DIR, f);
  let rec;
  try { rec = JSON.parse(fs.readFileSync(p, 'utf8')); } catch { fs.rmSync(p, { force: true }); continue; }
  if (rec.scope !== 'turn' || !Number.isInteger(rec.pid) || !rec.match) continue;
  const live = commandLine(rec.pid);
  if (live && live.includes(String(rec.match))) { kill(rec.pid); report.push(`stopped pid ${rec.pid} (${f})`); }
  else report.push(`pid ${rec.pid} (${f}) not running or command changed, record removed`);
  fs.rmSync(p, { force: true });
}
trace('cleanup-processes', { report });
if (report.length) process.stdout.write(`cleanup-agent-processes: ${report.join('; ')}\n`);
process.exit(0);