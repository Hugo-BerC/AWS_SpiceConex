// Lints every policies/*.json (spec iam-policies-and-denied-actions, MVP criterion 13).
// Rules: JSON parses, placeholders only (no 12-digit number), no `*` or `service:*` action,
// iam:PassRole only with iam:PassedToService, every action is one reviewed in
// docs/reviews/iam-policy-action-review.md, and `Resource: "*"` only for actions whose
// Service Authorization Reference entry lists no resource type.
// Usage: node scripts/check-policies.mjs [--root <dir>]
import { readdirSync, readFileSync } from 'node:fs';
import { dirname, join } from 'node:path';
import { fileURLToPath, pathToFileURL } from 'node:url';

/** Actions reviewed against the SAR (docs/reviews/iam-policy-action-review.md). */
export const REVIEWED_ACTIONS = new Set([
  'ssm:DescribeInstanceInformation',
  'ec2:DescribeInstances',
  'ssm:StartSession',
  'ssm:TerminateSession',
  'ssm:ResumeSession',
  'ssmmessages:OpenDataChannel',
  'ssm:SendCommand',
  'ssm:DescribeDocument',
  'ssm:ListCommands',
  'ssm:ListCommandInvocations',
  'ssm:GetCommandInvocation',
  'ssm:CancelCommand',
]);
/** SAR lists no resource type for these, so `Resource: "*"` is the only form. */
export const NO_RESOURCE_TYPE = new Set([
  'ssm:DescribeInstanceInformation',
  'ec2:DescribeInstances',
  'ssm:ListCommands',
  'ssm:ListCommandInvocations',
  'ssm:GetCommandInvocation',
  'ssm:CancelCommand',
]);

const asArray = (v) => (v === undefined ? [] : [v].flat());

export function checkPolicy(name, text) {
  const problems = [];
  const add = (m) => problems.push(`${name}: ${m}`);
  let policy;
  try {
    policy = JSON.parse(text);
  } catch (e) {
    return [`${name}: invalid JSON (${e.message})`];
  }
  if (policy.Version !== '2012-10-17') add('Version must be 2012-10-17');
  if (/\b\d{12}\b/.test(text)) add('contains a 12-digit number: use the ACCOUNT_ID placeholder');
  const statements = asArray(policy.Statement);
  if (statements.length === 0) add('no statements');
  for (const s of statements) {
    const sid = s.Sid ?? '(no Sid)';
    if (s.Effect !== 'Allow') add(`${sid}: Effect must be Allow`);
    if (s.NotAction !== undefined || s.NotResource !== undefined) add(`${sid}: NotAction/NotResource is not allowed`);
    const actions = asArray(s.Action);
    if (actions.length === 0) add(`${sid}: no Action`);
    for (const a of actions) {
      if (a === '*' || a.endsWith(':*')) add(`${sid}: wildcard action ${a}`);
      else if (!REVIEWED_ACTIONS.has(a)) add(`${sid}: action ${a} was not reviewed against the SAR`);
      if (a === 'iam:PassRole' && s.Condition?.StringEquals?.['iam:PassedToService'] === undefined) {
        add(`${sid}: iam:PassRole needs iam:PassedToService`);
      }
    }
    const resources = asArray(s.Resource);
    if (resources.length === 0) add(`${sid}: no Resource`);
    if (resources.includes('*') && !actions.every((a) => NO_RESOURCE_TYPE.has(a))) {
      add(`${sid}: Resource "*" only for actions without a resource type`);
    }
  }
  return problems;
}

export function checkAll(root) {
  const dir = join(root, 'policies');
  const files = readdirSync(dir).filter((f) => f.endsWith('.json')).sort();
  return {
    files,
    problems: files.flatMap((f) => checkPolicy(`policies/${f}`, readFileSync(join(dir, f), 'utf8'))),
  };
}

function main() {
  const i = process.argv.indexOf('--root');
  const root = i >= 0 ? process.argv[i + 1] : join(dirname(fileURLToPath(import.meta.url)), '..');
  const { files, problems } = checkAll(root);
  if (problems.length > 0) {
    process.stderr.write(problems.map((p) => `POLICY: ${p}\n`).join(''));
    process.exit(1);
  }
  process.stdout.write(`check-policies: ${files.length} files ok (${files.join(', ')})\n`);
}
if (import.meta.url === pathToFileURL(process.argv[1]).href) main();