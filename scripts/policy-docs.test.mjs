// M5 layer A: closes iam-policies-and-denied-actions 1.3. Every IAM action in policies/*.json is listed in
// docs/11 section 7 and that section links the Service Authorization Reference page of its service prefix.
import assert from 'node:assert/strict';
import { readdirSync, readFileSync } from 'node:fs';
import { dirname, join } from 'node:path';
import test from 'node:test';
import { fileURLToPath } from 'node:url';
const root = join(dirname(fileURLToPath(import.meta.url)), '..');
const doc = readFileSync(join(root, 'docs', '11-aws-auth-and-security-model.md'), 'utf8');
const start = doc.indexOf('## 7. AWS capabilities and IAM actions');
const end = doc.indexOf('## 8. ');
const section7 = doc.slice(start, end);
const sar = {
  ssm: 'list_awssystemsmanager.html',
  ec2: 'list_amazonec2.html',
  ssmmessages: 'list_amazonmessagegatewayservice.html',
  sts: 'list_awssecuritytokenservice.html',
};
const actions = new Set();
for (const f of readdirSync(join(root, 'policies')).filter((n) => n.endsWith('.json'))) {
  const policy = JSON.parse(readFileSync(join(root, 'policies', f), 'utf8'));
  for (const s of policy.Statement) for (const a of [s.Action].flat()) actions.add(a);
}
test('section 7 was found and policies name actions', () => {
  assert.ok(start >= 0 && end > start);
  assert.ok(actions.size >= 6);
});
for (const action of [...actions].sort()) {
  test(`sar_link_for_${action}`, () => {
    assert.ok(section7.includes(action), `${action} is not listed in docs/11 section 7`);
    const prefix = action.split(':')[0];
    assert.ok(sar[prefix], `no SAR page known for prefix ${prefix}`);
    assert.ok(section7.includes(sar[prefix]), `docs/11 section 7 does not link ${sar[prefix]}`);
  });
}
