// PreToolUse hook (no matcher: every tool call is inspected, the script filters).
// While a workflow works in a worktree, blocks file writes into the owner's main checkout.
// Exit 2 blocks the call and sends stderr to the agent. Exit 0 allows it.
//
// Active marker: <main>/.agents/tasks/<task>/active-worktree (first line = worktree path).
// The workflow setup step writes it, the final step deletes it. A marker older than
// MARKER_MAX_AGE_MS is treated as stale and ignored, so a crashed workflow cannot lock the owner out.
// No valid marker: allow everything (the owner's own work is never blocked).
// Allowed even when active: <main>/.worktrees/** and <main>/.agents/tasks/**, and anything outside <main>.
// Limits: path text hidden in variables, encoded commands or scripts is not visible to this hook.
// Kiro's permission rules and guard-shell stay the primary controls. This is an extra layer.
import fs from 'node:fs';
import path from 'node:path';
import { ROOT, readStdin, trace, norm } from './lib.mjs';

const MARKER_MAX_AGE_MS = 12 * 60 * 60 * 1000;
const CASE_FOLD = process.platform === 'win32' || process.platform === 'darwin';

function mainRoot() {
  if (process.env.SPICECONEX_GUARD_ROOT) return path.resolve(process.env.SPICECONEX_GUARD_ROOT);
  const n = norm(ROOT);
  const i = n.toLowerCase().indexOf('/.worktrees/');
  return path.resolve(i >= 0 ? n.slice(0, i) : ROOT);
}
// Resolve junctions and symlinks on the deepest existing ancestor, and drop the \\?\ prefix.
function real(p) {
  let r = path.resolve(String(p).replace(/^\\\\[?.]\\/, ''));
  const rest = [];
  for (;;) {
    try {
      const base = fs.realpathSync.native(r).replace(/^\\\\[?.]\\/, '');
      return rest.length ? path.join(base, ...rest.reverse()) : base;
    } catch {
      const up = path.dirname(r);
      if (up === r) return path.resolve(r);
      rest.push(path.basename(r));
      r = up;
    }
  }
}
const key = (p) => {
  const n = norm(real(p)).replace(/\/+$/, '');
  return CASE_FOLD ? n.toLowerCase() : n;
};

function activeMarkers(main) {
  const dir = path.join(main, '.agents', 'tasks');
  const found = [];
  try {
    for (const e of fs.readdirSync(dir, { withFileTypes: true })) {
      if (!e.isDirectory()) continue;
      const f = path.join(dir, e.name, 'active-worktree');
      try {
        const st = fs.statSync(f);
        if (st.isFile() && Date.now() - st.mtimeMs < MARKER_MAX_AGE_MS) found.push(f);
      } catch { /* no marker in this task */ }
    }
  } catch { /* no tasks dir */ }
  return found;
}

// true when p is inside main but outside .worktrees/** and .agents/tasks/**
function forbidden(p, main) {
  const k = key(p);
  const m = key(main);
  if (k !== m && !k.startsWith(m + '/')) return false;
  const rel = k.slice(m.length + 1);
  if (rel === '.worktrees' || rel.startsWith('.worktrees/')) return false;
  if (rel === '.agents/tasks' || rel.startsWith('.agents/tasks/')) return false;
  return true;
}

const WRITE_TOOL = /(write|replace|edit|create|append|insert|delete|remove|patch|move|rename|save|mkdir)/i;
const SHELL_TOOL = /^(execute_pwsh|execute_bash|executebash|shell|bash|powershell|pwsh|run_command|run_in_terminal)$/i;
const PATH_KEY = /^(path|file_?path|file|files|paths|target|dest|destination|new_?path|output|edits|changes)$/i;

function collectPaths(v, out, depth = 0) {
  if (depth > 3 || v == null) return;
  if (typeof v === 'string') { out.push(v); return; }
  if (Array.isArray(v)) { for (const x of v) collectPaths(x, out, depth + 1); return; }
  if (typeof v === 'object') {
    for (const [k, x] of Object.entries(v)) if (PATH_KEY.test(k)) collectPaths(x, out, depth + 1);
  }
}

// Shell commands that write files, or interpreters that can.
const WRITE_VERBS = new RegExp(
  '(^|[\\s;|&(])(' +
    'set-content|add-content|out-file|new-item|copy-item|move-item|remove-item|rename-item|clear-content|tee-object|export-\\w+|' +
    'sc|ac|ni|ci|cpi|mi|ri|ren|tee|cp|mv|rm|mkdir|rmdir|rd|md|del|erase|touch|ln|install|truncate|dd|' +
    'copy|move|xcopy|robocopy|attrib|icacls|' +
    'node|python3?|py|pwsh|powershell|cmd|bash|sh|ruby|perl|php|deno|bun' +
    ')(?=[\\s;|&)]|$)|sed\\s+-i|\\bwriteall\\w*|\\[?(system\\.)?io\\.(file|directory)\\]?::|\\.write\\(|\\bcreatetext\\b|>\\s*[^\\s&|]',
  'i',
);
const GIT_WRITE = /^(add|commit|checkout|switch|restore|reset|merge|rebase|stash|apply|am|pull|cherry-pick|revert|rm|mv|clean|tag|branch|init|clone|config|submodule)$/i;

function tokens(cmd) {
  return cmd.split(/[\s"'`,;()|&<>=]+/).filter(Boolean);
}
function pathLike(t) {
  return /[\\/]/.test(t) || /^[A-Za-z]:/.test(t) || /^\.{1,2}$/.test(t) || /\.[A-Za-z0-9]{1,8}$/.test(t);
}

function shellTargets(command, cwd0, main) {
  const hits = [];
  const segs = command.split(/\r?\n|;|&&|\|\||\|/);
  let cwd = cwd0;
  const mainRe = new RegExp(
    norm(main).replace(/[.*+?^${}()|[\]\\]/g, '\\$&') + '(?:/[^\\s"\'`;|&<>()]*)?',
    'gi',
  );
  for (const raw of segs) {
    const seg = raw.trim();
    if (!seg) continue;
    const cd = seg.match(/^(?:cd|chdir|set-location|sl|pushd)\s+(?:-path\s+|\/d\s+)?["']?([^"']+?)["']?\s*$/i);
    if (cd) { cwd = path.resolve(cwd, cd[1]); continue; }
    const git = seg.match(/^git\s+(?:-C\s+("[^"]+"|'[^']+'|\S+)\s+)?(?:-[-\w=]+\s+)*([\w-]+)/i);
    if (git) {
      if (GIT_WRITE.test(git[2])) hits.push(git[1] ? path.resolve(cwd, git[1].replace(/^["']|["']$/g, '')) : cwd);
      continue;
    }
    const n = norm(seg).replace(/\/\/[?.]\//g, '');
    const abs = n.match(mainRe) || [];
    const writes = WRITE_VERBS.test(seg);
    if (!writes) continue;
    for (const a of abs) hits.push(a);
    // Relative targets resolve against the working directory.
    const toks = tokens(seg);
    const first = toks[0] ? toks[0].toLowerCase() : '';
    const rel = toks.slice(1).filter((t) => !t.startsWith('-') && !path.isAbsolute(t) && !/^[A-Za-z]:/.test(t));
    // While the working directory is the forbidden area, every non-flag token after the verb is a candidate target.
    const cwdForbidden = forbidden(cwd, main);
    for (const t of rel) {
      if (cwdForbidden || pathLike(t)) hits.push(path.resolve(cwd, t));
      if (cwdForbidden && /^[$%]/.test(t)) hits.push(cwd);
    }
    // Redirect target: `> file` or `>> file`.
    for (const m of seg.matchAll(/>>?\s*["']?([^\s"'&|]+)/g)) if (!/^&?\d$/.test(m[1])) hits.push(path.resolve(cwd, m[1]));
    // First positional argument of a write cmdlet or utility without a dot or slash (e.g. `Set-Content foo x`).
    if (/^(set-content|add-content|out-file|new-item|tee|touch|mkdir|md|sc|ac|ni)$/.test(first) && rel[0]) hits.push(path.resolve(cwd, rel[0]));
  }
  return hits;
}

function main() {
  const root = mainRoot();
  const markers = activeMarkers(root);
  if (markers.length === 0) { trace('guard-worktree', { decision: 'allow', why: 'no active marker' }); return 0; }
  const ev = readStdin();
  let tool = String(ev.tool_name || '');
  if (!tool) {
    // Fail closed while a marker is active: unreadable or empty input is not a free pass.
    process.stderr.write('Blocked by guard-worktree: hook input unreadable or missing tool_name while a workflow is active.\n');
    return 2;
  }
  let input = ev.tool_input || {};
  const cwd = path.resolve(String(input.cwd || input.working_directory || ev.cwd || process.cwd()));
  // Deferred tools (fs_append, delete_file, ...) arrive as tool_call with the real name and arguments nested.
  if (tool === 'tool_call') {
    tool = String(input.tool_id || '').replace(/^tool::/i, '');
    input = input.arguments && typeof input.arguments === 'object' ? input.arguments : {};
  }
  let targets = [];
  const command = typeof input.command === 'string' ? input.command : typeof input.cmd === 'string' ? input.cmd : '';
  if (SHELL_TOOL.test(tool) || (command && !WRITE_TOOL.test(tool))) {
    targets = shellTargets(command, cwd, root);
  } else if (WRITE_TOOL.test(tool)) {
    const raw = [];
    if (ev.file_path) raw.push(String(ev.file_path));
    collectPaths(input, raw);
    targets = raw.map((p) => path.resolve(cwd, p));
  }
  const bad = targets.find((t) => forbidden(t, root));
  if (bad) {
    trace('guard-worktree', { decision: 'block', tool, target: norm(bad) });
    process.stderr.write(
      `Blocked by .kiro/hooks guard-worktree: a workflow is active (${norm(path.relative(root, markers[0]))}) and this call writes to ${norm(bad)}, inside the owner's main checkout. ` +
        `Write only under .worktrees/** or .agents/tasks/** using absolute paths. Do not retry this call.\n`,
    );
    return 2;
  }
  trace('guard-worktree', { decision: 'allow', tool });
  return 0;
}

let code = 0;
try {
  code = main();
} catch (e) {
  // Fail closed only while a marker is active.
  let active = false;
  try { active = activeMarkers(mainRoot()).length > 0; } catch { /* ignore */ }
  if (active) {
    process.stderr.write(`Blocked by guard-worktree: internal error while a workflow is active (${String(e && e.message)}).\n`);
    code = 2;
  }
}
process.exit(code);
