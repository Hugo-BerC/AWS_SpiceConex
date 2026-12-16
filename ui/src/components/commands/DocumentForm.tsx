import { useMemo, useRef, useState } from 'react';
import { toAppError, type api as realApi } from '../../api';
import type { AppErrorDto } from '../../generated/AppErrorDto';
import type { AutomationDocSummaryDto } from '../../generated/AutomationDocSummaryDto';
import type { ContextDto } from '../../generated/ContextDto';
import type { DocumentPlanRequest } from '../../generated/DocumentPlanRequest';
import type { FleetDto } from '../../generated/FleetDto';
import { Field } from '../automation/ParamForm';
import { DocumentList } from '../automation/DocumentList';
import { ErrorText } from '../automation/ErrorText';
import { DeniedNotice } from '../DeniedNotice';
import { checkDocForm, platformReason, type DocForm } from './docModel';
import { NodePicker } from './NodePicker';
export type DocumentApi = Pick<typeof realApi, 'commandListDocuments' | 'commandDescribeDocument'>;
interface Props {
  context: ContextDto | null;
  values: DocForm;
  onChange: (v: DocForm) => void;
  fleet: FleetDto | null;
  production: boolean;
  /** Why the form is disabled, or null when it can be used. */
  disabledReason: string | null;
  busy: boolean;
  error: AppErrorDto | null;
  onPlan: (r: DocumentPlanRequest) => void;
  api: DocumentApi;
}
/** "Any SSM document" (ADR-0014 amendment 2): pick a Run Command document the account can see,
 * fill the parameters its schema declares, pick the nodes it can run on, then create a plan. The
 * review and the one Execute button are the same as for every other command. */
export function DocumentForm(p: Props) {
  const [touched, setTouched] = useState(false);
  const [docError, setDocError] = useState<AppErrorDto | null>(null);
  const [loading, setLoading] = useState(false);
  const seq = useRef(0);
  const { problems, request } = useMemo(
    () => checkDocForm(p.values, p.production),
    [p.values, p.production],
  );
  const listApi = useMemo(
    () => ({ automationListDocuments: p.api.commandListDocuments }),
    [p.api.commandListDocuments],
  );
  const set = (patch: Partial<DocForm>) => p.onChange({ ...p.values, ...patch });
  const show = (k: string) => (touched ? problems[k] : undefined);
  const off = p.disabledReason !== null || p.busy;
  const doc = p.values.doc;
  const open = (ref: AutomationDocSummaryDto, version: string, keep: DocForm) => {
    const mine = ++seq.current;
    setLoading(true);
    setDocError(null);
    p.api.commandDescribeDocument(ref.api_name, version).then(
      (full) => {
        if (mine !== seq.current) return;
        setLoading(false);
        p.onChange({
          ...keep,
          ref,
          doc: full,
          version,
          values: Object.fromEntries(
            full.parameters.map((q) => [
              q.name,
              keep.ref?.api_name === ref.api_name ? (keep.values[q.name] ?? '') : '',
            ]),
          ),
        });
      },
      (e: unknown) => {
        if (mine !== seq.current) return;
        setLoading(false);
        setDocError(toAppError(e));
      },
    );
  };
  return (
    <form
      className="card plan-form document-form"
      aria-label="Document form"
      onSubmit={(e) => {
        e.preventDefault();
        setTouched(true);
        if (request !== null && p.disabledReason === null) p.onPlan(request);
      }}
    >
      <p className="note">
        Runs any Run Command document of this account and Region (Amazon, yours, shared with you,
        public or third party). The version is resolved to a number when you plan. Documents that
        take no parameters run as they are.
      </p>
      <div className="doc-pick">
        <DocumentList
          kind="document"
          initialOwner="amazon"
          context={p.context}
          api={listApi}
          selected={p.values.ref?.api_name ?? null}
          onSelect={(ref) =>
            open(ref, '$DEFAULT', {
              ...p.values,
              ref: null,
              doc: null,
              values: {},
              version: '$DEFAULT',
            })
          }
        />
        <div className="doc-detail">
          <ErrorText error={docError} />
          {loading && <p className="note">Loading the document…</p>}
          {doc === null || p.values.ref === null ? (
            <p className="empty">Select a document to see its parameters.</p>
          ) : (
            <>
              <h3>
                <span className="mono">{doc.name}</span>
              </h3>
              <p>
                Owner {doc.owner}, version {doc.version}
                {doc.platform_types.length > 0 && <>, platforms {doc.platform_types.join(', ')}</>}
              </p>
              {doc.description !== '' && <p className="auto-desc">{doc.description}</p>}
              <label>
                Version
                <select
                  value={p.values.version}
                  disabled={off}
                  onChange={(e) => {
                    if (p.values.ref !== null) open(p.values.ref, e.target.value, p.values);
                  }}
                >
                  <option value="$DEFAULT">Default version</option>
                  <option value="$LATEST">Latest version</option>
                  <option value={doc.version}>Version {doc.version}</option>
                </select>
              </label>
              {doc.schema_limited && (
                <p className="warnbox" role="note">
                  The document content could not be read. Types come from DescribeDocument, and
                  allowed values and patterns are checked by AWS only.
                </p>
              )}
              <fieldset disabled={off} className="params-grid">
                <legend>Parameters ({doc.parameters.length})</legend>
                {doc.parameters.map((q) => (
                  <Field
                    key={q.name}
                    p={q}
                    value={p.values.values[q.name] ?? ''}
                    fleet={p.fleet}
                    onChange={(v) => set({ values: { ...p.values.values, [q.name]: v } })}
                  />
                ))}
                {doc.parameters.length === 0 && (
                  <p className="empty">This document has no parameters.</p>
                )}
              </fieldset>
            </>
          )}
        </div>
      </div>
      {show('document') !== undefined && <p role="alert">{show('document')}</p>}
      <fieldset disabled={off} className="limits half">
        <legend>Limits</legend>
        <label>
          {`Concurrency (1 to ${p.production ? 10 : 50}${p.production ? ' in production' : ''})`}
          <input
            inputMode="numeric"
            value={p.values.concurrency}
            onChange={(e) => set({ concurrency: e.target.value })}
          />
        </label>
        {show('concurrency') !== undefined && <p role="alert">{show('concurrency')}</p>}
        <label>
          Errors allowed before sending stops
          <input
            inputMode="numeric"
            value={p.values.errors}
            onChange={(e) => set({ errors: e.target.value })}
          />
        </label>
        {show('errors') !== undefined && <p role="alert">{show('errors')}</p>}
        <label>
          Delivery timeout (seconds)
          <input
            inputMode="numeric"
            value={p.values.timeout}
            onChange={(e) => set({ timeout: e.target.value })}
          />
        </label>
        {show('timeout') !== undefined && <p role="alert">{show('timeout')}</p>}
      </fieldset>
      <fieldset disabled={off}>
        <NodePicker
          screen="document"
          fleet={p.fleet}
          selected={p.values.selected}
          onChange={(selected) => set({ selected })}
          legend="Targets (1 to 50, Online nodes the document supports)"
          unavailable={(r) =>
            r.readiness !== 'Ready'
              ? `not Online (${r.not_ready_cause ?? r.readiness})`
              : platformReason(doc, r)
          }
        />
        {show('targets') !== undefined && <p role="alert">{show('targets')}</p>}
      </fieldset>
      {touched &&
        Object.entries(problems)
          .filter(([k]) => k.startsWith('param-'))
          .map(([k, text]) => (
            <p key={k} role="alert">
              {text}
            </p>
          ))}
      {p.error !== null && (
        <div className="error" role="alert">
          {p.error.denied_action !== null ? (
            <DeniedNotice error={p.error} />
          ) : (
            <>
              <strong>{p.error.user_message}</strong>
              {p.error.detail_redacted !== '' && <pre>{p.error.detail_redacted}</pre>}
            </>
          )}
        </div>
      )}
      <div className="form-actions">
        <button type="submit" className="primary" disabled={off || (touched && request === null)}>
          Create plan
        </button>
        {p.disabledReason !== null && <span role="note">{p.disabledReason}</span>}
      </div>
    </form>
  );
}
