import { useState } from 'react';
import type { SettingsDto } from '../generated/SettingsDto';
import type { SettingsInput } from '../generated/SettingsInput';

function lines(text: string): string[] {
  return text
    .split('\n')
    .map((l) => l.trim())
    .filter((l) => l !== '');
}

export function Settings({
  settings,
  onSave,
}: {
  settings: SettingsDto | null;
  onSave: (s: SettingsInput) => void;
}) {
  const [prod, setProd] = useState<string | null>(null);
  const [ro, setRo] = useState<string | null>(null);
  if (settings === null) return <p>Loading settings…</p>;
  const prodText = prod ?? settings.production_patterns.join('\n');
  const roText = ro ?? settings.read_only_patterns.join('\n');
  return (
    <section aria-label="Settings" className="narrow">
      <div className="screen-head">
        <h2>Settings</h2>
      </div>
      <p>Patterns match the profile name or the account ID. * is the only wildcard.</p>
      <div className="stack">
        <label>
          Production patterns (one per line)
          <textarea value={prodText} onChange={(e) => setProd(e.target.value)} />
        </label>
        <label>
          Read-only patterns (one per line)
          <textarea value={roText} onChange={(e) => setRo(e.target.value)} />
        </label>
        <button
          type="button"
          className="primary"
          onClick={() =>
            onSave({
              production_patterns: lines(prodText),
              read_only_patterns: lines(roText),
              device_code: settings.device_code,
              aws_cli_path: settings.aws_cli_path,
              plugin_path: settings.plugin_path,
              refresh_minutes: settings.refresh_minutes,
              update_notice: settings.update_notice,
            })
          }
        >
          Save settings
        </button>
      </div>
    </section>
  );
}
