import type { ProfileListDto } from '../generated/ProfileListDto';

/** Text for one discovery result. Names the file read, the count, and the skipped sections with the
 * reason. Plain text only. The backend sends no config values. */
export function discoverySummary(d: ProfileListDto): string | null {
  const where = d.source_path ?? 'the AWS config file';
  const n = d.profiles.length;
  switch (d.file_state) {
    case 'builtin':
      // One profile or none: say which file the AWS CLI read, so a different file than the
      // terminal's (AWS_CONFIG_FILE set only in a shell profile) is visible.
      if (n <= 1 && d.source_path !== null)
        return `"aws configure list-profiles" listed ${n === 0 ? 'no profiles' : `only "${d.profiles[0]?.name ?? ''}"`}, reading ${d.source_path}. If your terminal lists more, it uses another config file: start SpiceConex from that terminal, or check AWS_CONFIG_FILE.`;
      return null;
    case 'not_found':
      return `No AWS config file was found at ${where}. Create profiles with "aws configure sso", or start the app from a terminal where AWS_CONFIG_FILE is set.`;
    case 'unreadable':
      return `The AWS config file at ${where} exists but could not be read. Check that your user can read it.`;
    case 'no_path':
      return 'The app cannot tell where your AWS config file is, because neither AWS_CONFIG_FILE nor the home directory is set. Start the app from a terminal, or set AWS_CONFIG_FILE.';
    default:
      if (n === 0)
        return `No profiles found in ${where}. The file was read but has no [default] or [profile name] section.`;
      return d.skipped.length > 0 ? `${n} profile${n === 1 ? '' : 's'} found in ${where}.` : null;
  }
}

/** Shown when the list is empty or something was skipped, so an empty list is never silent. */
export function ProfileDiscovery({ discovery }: { discovery: ProfileListDto | null }) {
  if (discovery === null) return null;
  const text = discoverySummary(discovery);
  if (text === null) return null;
  const skipped = discovery.skipped;
  return (
    <section className="profile-discovery" aria-label="Profile discovery" role="status">
      <p data-testid="profile-discovery-text">{text}</p>
      {skipped.length > 0 && (
        <>
          <p>
            Skipped {skipped.length} section{skipped.length === 1 ? '' : 's'}:
          </p>
          <ul>
            {skipped.map((s, i) => (
              <li key={`${i}-${s.header}`}>
                <code>{s.header}</code>: {s.reason}
              </li>
            ))}
          </ul>
        </>
      )}
    </section>
  );
}
