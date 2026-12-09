// Validates the .kiro harness against the formats recorded in docs/12-kiro-capabilities.md.
// Usage: node validate-kiro-config.mjs [--all | --docs]      (CLI, prints OK or errors, exit 1 on error)
//        hook mode: reads a PostFileSave event on stdin and validates the whole harness (cheap), exit 2 on error.
import fs from 'node:fs';
import path from 'node:path';
import { readStdin, trace, ROOT, norm } from './lib.mjs';

const K = path.join(ROOT, '.kiro');
const errors = [];
const err = (file, msg) => errors.push(`${norm(path.relative(ROOT, file))}: ${msg}`);
const list = (dir, pred) => (fs.existsSync(dir) ? fs.readdirSync(dir).filter(pred) : []);

// Minimal front matter parser: `key: scalar`, `key: [json]`, `key: {json}`, and `key:` + block list of `- scalar`.
function frontMatter(text, file) {
  const m = text.replace(/\r\n/g, '\n').match(/^---\n([\s\S]*?)\n---\n?([\s\S]*)$/);
  if (!m) { err(file, 'missing YAML front matter'); return null; }
  const data = {};
  let key = null;
  for (const line of m[1].split('\n')) {
    if (!line.trim() || line.trim().startsWith('#')) continue;
    const item = line.match(/^\s+-\s+(.*)$/);
    if (item && key) { (data[key] ||= []).push(item[1].trim().replace(/^["']|["']$/g, '')); continue; }
    const kv = line.match(/^([A-Za-z][A-Za-z0-9_]*):\s*(.*)$/);
    if (!kv) { err(file, `cannot parse front matter line: ${line}`); continue; }
    key = kv[1];
    let v = kv[2].trim();
    if (v === '') { data[key] = []; continue; }
    if (v.startsWith('[') || v.startsWith('{')) {
      try { data[key] = JSON.parse(v); } catch { err(file, `${key}: invalid inline JSON`); }
    } else if (v === 'true' || v === 'false') data[key] = v === 'true';
    else data[key] = v.replace(/^["']|["']$/g, '');
  }
  return { data, body: m[2] };
}

const TAGS = new Set(['read', 'write', 'shell', 'web', 'subagent', 'spec', 'context', '@mcp', '@powers', '@builtin', '*']);
const AGENT_KEYS = new Set(['name', 'description', 'tools', 'excludedTools', 'model', 'effortLevel', 'includeMcpJson', 'includePowers', 'mcpServers', 'resources', 'permissions', 'welcomeMessage', 'hooks']);
const TRIGGERS = new Set(['PreToolUse', 'PermissionRequest', 'PostToolUse', 'SessionStart', 'Stop', 'SubagentStop', 'UserPromptSubmit', 'PreTaskExec', 'PostTaskExec', 'PreCompact', 'PostCompact', 'PostFileCreate', 'PostFileSave', 'PostFileDelete']);
const BUNDLED = new Set(['semantic_reviewer', 'wf-coder', 'wf-planner', 'wf-design', 'wf-design-reviewer', 'wf-code-reviewer', 'wf-review-aggregator', 'wf-auto-researcher', 'wf-pr-submitter', 'wf-pr-responder', 'coder', 'planner', 'orchestrator', 'validation', 'functional_task_alignment']);

const agents = {}; // name -> {tools}
function checkSteering() {
  const dir = path.join(K, 'steering');
  const files = list(dir, (f) => f.endsWith('.md'));
  if (!files.includes('autonomous-execution.md')) err(dir, 'autonomous-execution.md is required');
  for (const f of files) {
    const file = path.join(dir, f);
    const fm = frontMatter(fs.readFileSync(file, 'utf8'), file);
    if (!fm) continue;
    const inc = fm.data.inclusion;
    if (!['always', 'fileMatch', 'manual', 'auto'].includes(inc)) err(file, `inclusion must be always|fileMatch|manual|auto, got ${inc}`);
    if (inc === 'fileMatch' && !fm.data.fileMatchPattern) err(file, 'fileMatch needs fileMatchPattern');
    if (inc === 'auto' && (!fm.data.name || !fm.data.description)) err(file, 'auto needs name and description');
    if (f === 'autonomous-execution.md' && inc !== 'always') err(file, 'must be inclusion: always');
    for (const ref of fm.body.matchAll(/#\[\[file:([^\]]+)\]\]/g)) if (!fs.existsSync(path.join(ROOT, ref[1]))) err(file, `broken #[[file:${ref[1]}]]`);
  }
}

const skills = new Set();
function checkSkills() {
  const dir = path.join(K, 'skills');
  for (const d of list(dir, (f) => fs.statSync(path.join(dir, f)).isDirectory())) {
    const file = path.join(dir, d, 'SKILL.md');
    if (!fs.existsSync(file)) { err(path.join(dir, d), 'missing SKILL.md'); continue; }
    skills.add(d);
    const fm = frontMatter(fs.readFileSync(file, 'utf8'), file);
    if (!fm) continue;
    const { name, description } = fm.data;
    if (name !== d) err(file, `name "${name}" must equal directory "${d}"`);
    if (!/^[a-z0-9]([a-z0-9-]*[a-z0-9])?$/.test(name || '') || /--/.test(name || '') || (name || '').length > 64) err(file, 'invalid skill name');
    if (!description || description.length > 1024) err(file, 'description must be 1 to 1024 chars');
    for (const h of ['## Procedure', '## References', '## Validation']) if (!fm.body.includes(h) && !fm.body.includes(h + ':')) {
      if (!(h === '## Procedure' && /## Procedure/.test(fm.body))) err(file, `missing section ${h}`);
    }
    if (fm.body.length < 800) err(file, 'skill body too short to be actionable');
  }
}

function checkAgents() {
  const dir = path.join(K, 'agents');
  for (const f of list(dir, (x) => x.endsWith('.md'))) {
    const file = path.join(dir, f);
    const fm = frontMatter(fs.readFileSync(file, 'utf8'), file);
    if (!fm) continue;
    const d = fm.data;
    for (const k of Object.keys(d)) if (!AGENT_KEYS.has(k)) err(file, `unknown front matter key ${k}`);
    if (d.name !== f.replace(/\.md$/, '')) err(file, 'name must equal file name');
    if (!d.description) err(file, 'description required');
    if (!Array.isArray(d.tools) || d.tools.length === 0) err(file, 'tools must be a non-empty list of tags');
    else for (const t of d.tools) if (!TAGS.has(t)) err(file, `invalid tool tag ${t}`);
    // includeMcpJson may be true only for the two agents that load the read-only AWS documentation MCP (.kiro/AGENTS.md section 6).
    const MCP_OK = new Set(['aws-ssm-specialist', 'security-reviewer']);
    if ((d.includeMcpJson !== false && !(MCP_OK.has(d.name) && d.includeMcpJson === true)) || d.includePowers !== false) err(file, 'includePowers must be false, and includeMcpJson must be false except for the docs-MCP agents');
    const res = Array.isArray(d.resources) ? d.resources : [];
    let skillCount = 0;
    for (const r of res) {
      const m = String(r).match(/^(file|skill):\/\/(.+)$/);
      if (!m) { err(file, `resource must be file:// or skill://: ${r}`); continue; }
      if (!fs.existsSync(path.join(ROOT, m[2]))) err(file, `resource not found: ${m[2]}`);
      if (m[1] === 'skill') skillCount++;
    }
    if (skillCount < 1) err(file, 'agent needs at least one skill resource');
    if (!res.includes('file://.kiro/steering/autonomous-execution.md')) err(file, 'must list autonomous-execution.md in resources');
    if (!/autonomous-execution/.test(fm.body)) err(file, 'prompt must reference the autonomous-execution policy');
    for (const h of ['Purpose', 'Responsibilities', 'Scope', 'Inputs and outputs', 'Collaboration boundaries', 'Completion criteria']) if (!fm.body.includes(`## ${h}`)) err(file, `prompt missing section "${h}"`);
    if (d.permissions) {
      const rules = d.permissions.rules;
      if (!Array.isArray(rules) || rules.some((r) => !r.capability || !['allow', 'deny', 'ask', 'evaluate'].includes(r.effect))) err(file, 'invalid permissions.rules');
    }
    agents[d.name] = { tools: d.tools || [] };
  }
}

function checkHooks() {
  const dir = path.join(K, 'hooks');
  for (const f of list(dir, (x) => x.endsWith('.json'))) {
    const file = path.join(dir, f);
    let j;
    try { j = JSON.parse(fs.readFileSync(file, 'utf8')); } catch (e) { err(file, `invalid JSON: ${e.message}`); continue; }
    if (j.version !== 'v1') err(file, 'version must be "v1"');
    if (!Array.isArray(j.hooks) || j.hooks.length === 0) { err(file, 'hooks[] must be non-empty'); continue; }
    for (const h of j.hooks) {
      if (!h.name) err(file, 'hook needs name');
      if (!TRIGGERS.has(h.trigger)) err(file, `unknown trigger ${h.trigger}`);
      if (h.matcher) { try { new RegExp(h.matcher); } catch { err(file, `invalid matcher regex ${h.matcher}`); } }
      const a = h.action || {};
      if (a.type === 'command') {
        if (!a.command) err(file, 'command action needs command');
        const s = String(a.command || '').match(/\.kiro\/hooks\/scripts\/[\w.-]+\.mjs/);
        if (!s || !fs.existsSync(path.join(ROOT, s[0]))) err(file, 'command must run an existing .kiro/hooks/scripts/*.mjs');
        if (!(h.timeout > 0 && h.timeout <= 60)) err(file, 'command hooks need timeout between 1 and 60 s');
      } else if (a.type === 'agent') { if (!a.prompt) err(file, 'agent action needs prompt'); }
      else err(file, 'action.type must be command or agent');
    }
  }
}

function checkWorkflows() {
  const dir = path.join(K, 'workflows');
  for (const f of list(dir, (x) => x.endsWith('.workflow.json'))) {
    const file = path.join(dir, f);
    let j;
    try { j = JSON.parse(fs.readFileSync(file, 'utf8')); } catch (e) { err(file, `invalid JSON: ${e.message}`); continue; }
    if (!j.name || !Array.isArray(j.steps) || j.steps.length === 0) { err(file, 'needs name and steps[]'); continue; }
    const ids = new Set();
    const inputs = new Set(Object.keys(j.inputs || {}));
    let stepCount = 0;
    const walk = (nodes, depth) => {
      if (depth > 8) err(file, 'nesting over 8');
      for (const n of nodes) {
        if (!n.id) { err(file, 'node without id'); continue; }
        if (ids.has(n.id)) err(file, `duplicate id ${n.id}`);
        ids.add(n.id);
        if (n.type === 'step') {
          stepCount++;
          if (!n.agent || !n.prompt) err(file, `step ${n.id} needs agent and prompt`);
          else {
            if (!agents[n.agent] && !BUNDLED.has(n.agent)) err(file, `step ${n.id}: unknown agent ${n.agent}`);
            if (n.artifacts && agents[n.agent] && !agents[n.agent].tools.some((t) => ['write', '@builtin', '*'].includes(t))) err(file, `step ${n.id}: artifacts need a writing agent`);
            if (!/autonomous-execution/.test(n.prompt)) err(file, `step ${n.id}: prompt must reference autonomous-execution`);
            for (const t of n.prompt.matchAll(/\{\{\s*([\w./-]+?)(\.output)?\s*\}\}/g)) {
              const v = t[1];
              if (v.startsWith('artifacts.')) continue;
              if (!inputs.has(v) && !ids.has(v) && v !== 'previous') err(file, `step ${n.id}: template {{${v}}} refers to nothing defined earlier`);
            }
          }
        } else if (n.type === 'repeat') {
          if (!(n.maxIterations >= 1 && n.maxIterations <= 1000) || !n.onMaxIterations) err(file, `repeat ${n.id} needs maxIterations and onMaxIterations`);
          if (n.stopCondition && n.stopWhen) err(file, `repeat ${n.id}: both stopCondition and stopWhen`);
          walk(n.steps || [], depth + 1);
        } else if (n.type === 'sequence') walk(n.steps || [], depth + 1);
        else if (n.type === 'parallel') walk(n.branches || [], depth + 1);
        else err(file, `unknown node type ${n.type}`);
      }
    };
    walk(j.steps, 1);
    if (stepCount > 50) err(file, 'over 50 steps');
  }
}

function checkSpecs() {
  const dir = path.join(K, 'specs');
  for (const s of list(dir, (f) => fs.statSync(path.join(dir, f)).isDirectory())) {
    const base = path.join(dir, s);
    const need = ['requirements.md', 'design.md', 'tasks.md'];
    const missing = need.filter((n) => !fs.existsSync(path.join(base, n)));
    if (missing.length) { err(base, `missing ${missing.join(', ')}`); continue; }
    const req = fs.readFileSync(path.join(base, 'requirements.md'), 'utf8');
    const tasks = fs.readFileSync(path.join(base, 'tasks.md'), 'utf8');
    const ids = new Set([...req.matchAll(/^\*\*(\d+\.\d+)\*\*/gm)].map((m) => m[1]));
    if (ids.size === 0) err(path.join(base, 'requirements.md'), 'no acceptance criteria (**N.M**)');
    if (!/^- \[[ x]\] \d+\./m.test(tasks)) err(path.join(base, 'tasks.md'), 'no checkbox tasks');
    const used = new Set();
    for (const m of tasks.matchAll(/_Requirements:\s*([^_]+)_/g)) for (const id of m[1].split(',').map((x) => x.trim())) { used.add(id); if (!ids.has(id)) err(path.join(base, 'tasks.md'), `unknown requirement id ${id}`); }
    for (const id of ids) if (!used.has(id)) err(path.join(base, 'tasks.md'), `criterion ${id} is not covered by any task`);
    for (const m of req.matchAll(/^\*\*(\d+\.\d+)\*\*\s*(.*)$/gm)) if (!/\d|`|\b(test|tests|script|scan|benchmark)\b|file exists/i.test(m[2])) err(path.join(base, 'requirements.md'), `criterion ${m[1]} names no number, test or check`);
  }
}

function checkDocs() {
  const roots = [path.join(ROOT, 'docs'), path.join(ROOT, '.kiro')];
  const future = /^(docs\/(reviews|release|ux|aws|next-phase)\/|\.kiro\/(run|settings)\/)/;
  const walkDir = (d) => fs.readdirSync(d, { withFileTypes: true }).flatMap((e) => (e.isDirectory() ? (e.name === 'node_modules' ? [] : walkDir(path.join(d, e.name))) : e.name.endsWith('.md') ? [path.join(d, e.name)] : []));
  for (const r of roots) for (const file of walkDir(r)) {
    const text = fs.readFileSync(file, 'utf8');
    for (const m of text.matchAll(/`((?:docs|policies|\.kiro)\/[A-Za-z0-9_./-]+\.(?:md|json|mjs))`/g)) {
      const p = m[1];
      if (/[<>]|X\.Y|NN|\bNNNN\b|<name>/.test(p) || future.test(p) && !fs.existsSync(path.join(ROOT, p))) continue;
      if (!fs.existsSync(path.join(ROOT, p))) err(file, `broken reference \`${p}\``);
    }
  }
}

const argv = process.argv.slice(2);
const hookMode = argv.length === 0;
const ev = hookMode ? readStdin() : {};
if (hookMode && ev.file_path && !/[\\/]\.kiro[\\/]/.test(String(ev.file_path))) { trace('validate-kiro-config', { skipped: ev.file_path }); process.exit(0); }

if (argv.includes('--docs')) checkDocs();
else { checkSteering(); checkSkills(); checkAgents(); checkHooks(); checkWorkflows(); checkSpecs(); if (argv.includes('--all')) checkDocs(); }

if (errors.length) {
  process.stderr.write(`validate-kiro-config: ${errors.length} problem(s)\n${errors.map((e) => `- ${e}`).join('\n')}\n`);
  trace('validate-kiro-config', { file: ev.file_path, errors: errors.length });
  process.exit(hookMode ? 2 : 1);
}
trace('validate-kiro-config', { file: ev.file_path, ok: true });
process.stdout.write('OK\n');
