// PreToolUse hook (matcher: shell). Blocks commands that the project rules forbid.
// Exit 2 blocks the tool call and sends stderr to the agent. Exit 0 allows it.
import { readStdin, trace } from './lib.mjs';

const ev = readStdin();
const input = ev.tool_input || {};
const command = String(input.command ?? input.cmd ?? input.script ?? '');

// Each rule is tested against the START of every command segment (split on ; && || | and newlines),
// so words inside commit messages or file contents do not match.
const MUTATING_VERB = '(create|delete|terminate|put|update|modify|start|stop|reboot|run|send|attach|detach|register|deregister|authorize|revoke|associate|disassociate|enable|disable|invoke|cancel)-[a-z0-9-]+';
const RULES = [
  [new RegExp(`^aws\\s+\\S+\\s+${MUTATING_VERB}`, 'i'), 'mutating AWS CLI call (no real AWS changes are allowed)'],
  [/^aws\s+(s3\s+(rm|mv|cp|sync)|configure\s+(set|sso|export-credentials)|sts\s+(assume-role|get-session-token)|cloudformation\s+deploy)/i, 'AWS CLI call that mutates state or handles credentials'],
  [/^aws\s+(secretsmanager\s+get-secret-value|ssm\s+get-parameters?\b.*--with-decryption)/i, 'secret retrieval from AWS'],
  [/^(terraform|tofu)\s+(apply|destroy|import)\b/i, 'infrastructure apply'],
  [/^(cdk|sam|pulumi)\s+(deploy|destroy|up)\b/i, 'infrastructure deploy'],
  [/^gh\s+(release\b|pr\s+merge\b|repo\s+(delete|edit)\b|workflow\s+run\b)/i, 'owner-only GitHub operation'],
  [/^git\s+push\b.*(\s--force\b|\s-f\b|\s--delete\b|\s--tags\b|\s:\S)/i, 'force, delete or tag push'],
  [/^git\s+push\s+\S+\s+(main|master)\b/i, 'push to the default branch'],
  [/^git\s+(reset\s+--hard|clean\s+-[a-z]*f)/i, 'destructive git command'],
  [/^(npm|pnpm|yarn)\s+publish\b|^cargo\s+publish\b|^twine\s+upload\b|^docker\s+push\b/i, 'package publication'],
  [/^(cat|type|gc|get-content|more|less|head|tail|cp|copy|xxd)\b.*(\.aws[\\/](credentials|sso|cli[\\/]cache)|\.ssh[\\/]|\.env\b|\.pem\b)/i, 'credential file access'],
  [/^(printenv|env|set)\s*$|^(gci|get-childitem|ls|dir)\s+env:/i, 'environment dump'],
  [/^\$?env:AWS_(SECRET_ACCESS_KEY|SESSION_TOKEN)/i, 'credential variable access'],
];

const segments = command.split(/\r?\n|;|&&|\|\||\|/).map((s) => s.trim().replace(/^[&.]\s+/, ''));
let hit = null;
for (const seg of segments) {
  for (const [re, why] of RULES) {
    if (re.test(seg)) { hit = why; break; }
  }
  if (hit) break;
}
if (hit) {
  trace('guard-shell', { decision: 'block', why: hit });
  process.stderr.write(`Blocked by .kiro/hooks guard-shell: ${hit}. See .kiro/steering/security.md and autonomous-execution.md. Do not retry this command.\n`);
  process.exit(2);
}
trace('guard-shell', { decision: 'allow', tool: ev.tool_name });
process.exit(0);