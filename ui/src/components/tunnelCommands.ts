/** Client command text for the SSH and RDP tunnel presets. Text only: the app never runs these. */
export const SSH_PORT = 22;
export const RDP_PORT = 3389;

const USER_RE = /^[A-Za-z0-9._-]{1,32}$/;

export function isSafeUser(user: string): boolean {
  return USER_RE.test(user);
}

/** `ssh -p <port> <user>@127.0.0.1`, or null when the user name is not safe. */
export function sshCommand(localPort: number, user: string): string | null {
  return isSafeUser(user) ? `ssh -p ${localPort} ${user}@127.0.0.1` : null;
}

export function rdpAddress(localPort: number): string {
  return `127.0.0.1:${localPort}`;
}

export function mstscCommand(localPort: number): string {
  return `mstsc /v:${rdpAddress(localPort)}`;
}
/** `nc -vz localhost <port>`: host and port are two arguments for nc. */
export function ncCommand(localPort: number): string {
  return `nc -vz localhost ${localPort}`;
}
export function curlCommand(localPort: number): string {
  return `curl -v http://localhost:${localPort}/`;
}
