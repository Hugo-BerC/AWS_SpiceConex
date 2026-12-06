// Routes terminal bytes from the `terminal_data` event to the open xterm tab of that run.
// Bytes that arrive before the tab exists are kept (bounded) and replayed on subscribe.
const MAX_BUFFERED_BYTES = 1024 * 1024;

type Listener = (bytes: Uint8Array) => void;

const listeners = new Map<string, Listener>();
const buffers = new Map<string, Uint8Array[]>();
const sizes = new Map<string, number>();

export function decodeBase64(text: string): Uint8Array {
  const raw = atob(text);
  const out = new Uint8Array(raw.length);
  for (let i = 0; i < raw.length; i++) out[i] = raw.charCodeAt(i);
  return out;
}

export function pushTerminalData(runId: string, base64: string): void {
  const bytes = decodeBase64(base64);
  const l = listeners.get(runId);
  if (l !== undefined) {
    l(bytes);
    return;
  }
  const chunks = buffers.get(runId) ?? [];
  let size = (sizes.get(runId) ?? 0) + bytes.length;
  chunks.push(bytes);
  while (size > MAX_BUFFERED_BYTES && chunks.length > 1) {
    const dropped = chunks.shift();
    size -= dropped?.length ?? 0;
  }
  buffers.set(runId, chunks);
  sizes.set(runId, size);
}

export function subscribeTerminal(runId: string, l: Listener): () => void {
  listeners.set(runId, l);
  for (const c of buffers.get(runId) ?? []) l(c);
  buffers.delete(runId);
  sizes.delete(runId);
  return () => {
    if (listeners.get(runId) === l) listeners.delete(runId);
  };
}

export function resetTerminalBus(): void {
  listeners.clear();
  buffers.clear();
  sizes.clear();
}
