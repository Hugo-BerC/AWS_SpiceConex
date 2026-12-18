// Small helpers for the terminal view: ordered keystroke sending and size reporting.

/** Sends keystrokes at once when idle. While a send is in flight, later keystrokes are joined and go
 * out in one call when it settles, so they always arrive in order and nothing waits on a timer. */
export function createInputQueue(
  send: (data: string) => Promise<unknown>,
  onError: (e: unknown) => void,
): (data: string) => void {
  let busy = false;
  let waiting = '';
  const flush = (data: string) => {
    busy = true;
    send(data)
      .catch(onError)
      .finally(() => {
        if (waiting === '') {
          busy = false;
          return;
        }
        const next = waiting;
        waiting = '';
        flush(next);
      });
  };
  return (data) => {
    if (busy) waiting += data;
    else flush(data);
  };
}

export interface SizeReporter {
  /** Remember the latest size and send it after `delayMs` of quiet. A 0 or NaN size is ignored. */
  schedule: (rows: number, cols: number) => void;
  /** Send the latest size now, unless it is already the one the backend has. */
  flush: () => void;
  dispose: () => void;
}

/** Debounced `terminal_resize` sender. Always ends with the final size, never sends 0x0, and
 * skips a size the backend already has. */
export function createSizeReporter(
  send: (rows: number, cols: number) => void,
  delayMs = 40,
): SizeReporter {
  let latest: [number, number] | null = null;
  let sent: [number, number] | null = null;
  let timer: ReturnType<typeof setTimeout> | undefined;
  const flush = () => {
    if (timer !== undefined) clearTimeout(timer);
    timer = undefined;
    if (latest === null) return;
    if (sent !== null && sent[0] === latest[0] && sent[1] === latest[1]) return;
    sent = latest;
    send(latest[0], latest[1]);
  };
  return {
    schedule: (rows, cols) => {
      if (!(rows > 0) || !(cols > 0)) return;
      latest = [rows, cols];
      if (timer !== undefined) clearTimeout(timer);
      timer = setTimeout(flush, delayMs);
    },
    flush,
    dispose: () => {
      if (timer !== undefined) clearTimeout(timer);
      timer = undefined;
    },
  };
}
