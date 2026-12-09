import { useState } from 'react';
import type { OutputDto } from '../../generated/OutputDto';

interface Props {
  output: OutputDto;
  name: string | null;
  onClose: () => void;
}

/** Output of one node (design section 5). Monospace text, `white-space: pre-wrap`, already cut and
 * redacted by the backend. Remote bytes can contain markup and escape sequences, so they are only
 * ever a React text child. */
export function OutputPanel({ output, name, onClose }: Props) {
  const [note, setNote] = useState<string | null>(null);
  const copy = (text: string) => {
    const clip = navigator.clipboard as Clipboard | undefined;
    if (clip === undefined) {
      setNote('Copy is not available here. Select the text instead.');
      return;
    }
    clip.writeText(text).then(
      () => setNote('Copied the displayed text.'),
      () => setNote('Copy failed. Select the text instead.'),
    );
  };
  return (
    <section className="output-panel" aria-label={`Output of ${output.node_id}`}>
      <h4>
        {name ?? ''} <code>{output.node_id}</code> {output.status}
        {output.status_details !== '' && output.status_details !== output.status
          ? `, ${output.status_details}`
          : ''}
      </h4>
      {output.not_visible_yet && (
        <p role="note">Not visible yet. AWS has not made this invocation available.</p>
      )}
      <h5>
        stdout (first 24,000 characters, {output.stdout.length.toLocaleString('en-US')} shown){' '}
        <button type="button" onClick={() => copy(output.stdout)}>
          Copy stdout
        </button>
      </h5>
      <pre className="output-box" tabIndex={0} aria-label="stdout">
        {output.stdout}
      </pre>
      {output.stdout_truncated && (
        <p role="note">Output may be longer. Full output is not kept by SpiceConex.</p>
      )}
      <h5>
        stderr (first 8,000 characters, {output.stderr.length.toLocaleString('en-US')} shown){' '}
        <button type="button" onClick={() => copy(output.stderr)}>
          Copy stderr
        </button>
      </h5>
      <pre className="output-box" tabIndex={0} aria-label="stderr">
        {output.stderr}
      </pre>
      {output.stderr_truncated && (
        <p role="note">Errors may be longer. Full output is not kept by SpiceConex.</p>
      )}
      {note !== null && <p role="status">{note}</p>}
      <button type="button" onClick={onClose}>
        Close output
      </button>
    </section>
  );
}
