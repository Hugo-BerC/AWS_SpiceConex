import type { AppErrorDto } from '../../generated/AppErrorDto';

/** `m:ss` for a number of seconds, never negative. */
export function mmss(seconds: number): string {
  const s = Math.max(0, Math.floor(seconds));
  return `${Math.floor(s / 60)}:${String(s % 60).padStart(2, '0')}`;
}

/** First 8 characters of a plan or run id, as the review and monitor headings show it. */
export function shortId(id: string): string {
  return id.slice(0, 8);
}

/** Why a plan can no longer be executed, in the words of docs/design/run-command-ui.md section 8.
 * The text is fixed per error kind. Nothing from AWS is part of it. */
export function outdatedText(e: AppErrorDto): string {
  switch (e.kind) {
    case 'PlanExpired':
      return 'The plan expired after 5 minutes. Create a new plan.';
    case 'PlanNotFound':
      return 'The plan was already used or no longer exists. Create a new plan.';
    case 'TargetsChanged':
      return 'The target set changed since the plan. Review the new set.';
    case 'ContextInvalidated':
      return 'The account no longer matches this context.';
    case 'ExecuteModeOff':
      return 'Execute mode is off for this context.';
    case 'ReadOnlyContext':
      return 'This context is read-only.';
    case 'AuditUnavailable':
      return 'The audit log cannot be written. Nothing was sent.';
    case 'GenerationChanged':
      return 'The context changed since the plan. Create a new plan.';
    default:
      return e.user_message;
  }
}

/** Text of a state chip for a node: the app's own normalised word, never the AWS string. */
export const CHIP_TEXT: Record<string, string> = {
  ok: 'ok',
  running: 'running',
  failed: 'failed',
  cancelled: 'cancelled',
  unknown: 'unknown',
};

export type ChipKind = 'ready' | 'starting' | 'failed' | 'ended' | 'unknown';

export function chipKind(chip: string): ChipKind {
  switch (chip) {
    case 'ok':
      return 'ready';
    case 'running':
      return 'starting';
    case 'failed':
      return 'failed';
    case 'cancelled':
      return 'ended';
    default:
      return 'unknown';
  }
}

export function lineCount(text: string): number {
  if (text === '') return 0;
  return text.split(/\r\n|\r|\n/).length;
}

export function byteLength(text: string): number {
  return new TextEncoder().encode(text).length;
}
