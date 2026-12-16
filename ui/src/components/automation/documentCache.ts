import type { AutomationDocSummaryDto } from '../../generated/AutomationDocSummaryDto';

export interface DocEntry {
  docs: AutomationDocSummaryDto[];
  next: string | null;
  complete: boolean;
}

/** Document lists already read in this session, per context, kind and owner. Switching owner back,
 * leaving and re-entering the screen, or typing in the filter never calls AWS again. */
export const documentCache = new Map<string, DocEntry>();
export function clearDocumentCache(): void {
  documentCache.clear();
}
