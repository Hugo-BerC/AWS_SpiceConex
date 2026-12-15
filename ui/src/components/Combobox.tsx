import {
  useEffect,
  useId,
  useLayoutEffect,
  useMemo,
  useRef,
  useState,
  type CSSProperties,
  type KeyboardEvent,
} from 'react';
import { createPortal } from 'react-dom';

export interface ComboOption {
  value: string;
  /** Text shown in the list and in the box once chosen. Untrusted text: rendered as text only. */
  label: string;
  /** Optional secondary text, shown after the label. Typing matches it too. */
  hint?: string;
}

interface Props {
  label: string;
  options: ComboOption[];
  value: string;
  onChange: (value: string) => void;
  disabled?: boolean;
  placeholder?: string;
  className?: string;
  /** Called each time the list opens (focus, click or the chevron). */
  onOpen?: () => void;
}

/** Typeable select (ARIA 1.2 combobox with a listbox popup). Typing filters by case-insensitive
 * substring, Arrow keys move, Enter chooses, Escape closes and restores the chosen text. The list
 * source is the caller's: nothing here reads a file or calls the backend. */
export function Combobox({
  label,
  options,
  value,
  onChange,
  disabled = false,
  placeholder,
  className,
  onOpen,
}: Props) {
  const id = useId();
  const listId = `${id}-list`;
  const [open, setOpen] = useState(false);
  const [typed, setTyped] = useState(false);
  const [query, setQuery] = useState('');
  const [active, setActive] = useState(0);
  const inputRef = useRef<HTMLInputElement>(null);
  const listRef = useRef<HTMLUListElement>(null);
  const [place, setPlace] = useState<CSSProperties>({});
  // The list is drawn in document.body at fixed coordinates taken from the input, so no ancestor
  // overflow, stacking context or theme layer can clip or cover it (it was invisible under the
  // context bar in the macOS webview).
  useLayoutEffect(() => {
    if (!open) return;
    const update = (e?: Event) => {
      if (e !== undefined && e.target === listRef.current) return;
      const box = inputRef.current?.getBoundingClientRect();
      if (box === undefined) return;
      const below = window.innerHeight - box.bottom - 8;
      const above = box.top - 8;
      const up = below < 160 && above > below;
      setPlace({
        ...(up ? { bottom: window.innerHeight - box.top + 2 } : { top: box.bottom + 2 }),
        left: box.left,
        minWidth: box.width,
        maxHeight: Math.max(Math.min(up ? above : below, 256), 80),
      });
    };
    update();
    window.addEventListener('resize', update);
    window.addEventListener('scroll', update, true);
    return () => {
      window.removeEventListener('resize', update);
      window.removeEventListener('scroll', update, true);
    };
  }, [open]);
  const chosen = options.find((o) => o.value === value);
  const needle = query.trim().toLowerCase();
  const shown = useMemo(
    () =>
      typed && needle !== ''
        ? options.filter(
            (o) =>
              o.label.toLowerCase().includes(needle) ||
              (o.hint?.toLowerCase().includes(needle) ?? false),
          )
        : options,
    [options, typed, needle],
  );
  const index = Math.min(active, Math.max(shown.length - 1, 0));
  // Keep the active option (the chosen one on open) in view in a long list.
  useEffect(() => {
    if (!open) return;
    const el = listRef.current?.querySelector<HTMLElement>('[data-active="true"]');
    el?.scrollIntoView?.({ block: 'nearest' });
  }, [open, index]);
  const close = () => {
    setOpen(false);
    setTyped(false);
    setQuery('');
    setActive(0);
  };
  const openAll = () => {
    onOpen?.();
    setTyped(false);
    setQuery('');
    setOpen(true);
    setActive(
      Math.max(
        options.findIndex((o) => o.value === value),
        0,
      ),
    );
  };
  const commitOnBlur = () => {
    const exact = typed
      ? options.find((o) => o.label.toLowerCase() === query.trim().toLowerCase())
      : undefined;
    if (exact !== undefined && exact.value !== value) onChange(exact.value);
    close();
  };
  const choose = (o: ComboOption) => {
    onChange(o.value);
    close();
  };
  const onKeyDown = (e: KeyboardEvent<HTMLInputElement>) => {
    if (e.key === 'ArrowDown' || e.key === 'ArrowUp') {
      e.preventDefault();
      if (!open) {
        openAll();
        return;
      }
      const n = shown.length;
      if (n > 0) setActive((index + (e.key === 'ArrowDown' ? 1 : n - 1)) % n);
    } else if (e.key === 'Enter') {
      if (open) {
        e.preventDefault();
        const o = shown[index];
        if (o !== undefined) choose(o);
      }
    } else if (e.key === 'Escape') {
      if (open) {
        e.preventDefault();
        e.stopPropagation();
        close();
      }
    } else if (e.key === 'Home' && open) {
      e.preventDefault();
      setActive(0);
    } else if (e.key === 'End' && open) {
      e.preventDefault();
      setActive(Math.max(shown.length - 1, 0));
    }
  };
  const optionId = (i: number) => `${id}-opt-${i}`;
  return (
    <div className={className === undefined ? 'combo' : `combo ${className}`}>
      <label htmlFor={id}>{label}</label>
      <span className="combo-box">
        <input
          id={id}
          ref={inputRef}
          role="combobox"
          type="text"
          aria-expanded={open}
          aria-controls={listId}
          aria-autocomplete="list"
          aria-activedescendant={open && shown.length > 0 ? optionId(index) : undefined}
          autoComplete="off"
          spellCheck={false}
          disabled={disabled}
          placeholder={placeholder}
          title={chosen?.label}
          value={typed ? query : (chosen?.label ?? '')}
          onFocus={(e) => {
            e.currentTarget.select();
            openAll();
          }}
          onClick={() => {
            if (!open) openAll();
          }}
          onChange={(e) => {
            setTyped(true);
            setQuery(e.target.value);
            setActive(0);
            setOpen(true);
          }}
          onKeyDown={onKeyDown}
          onBlur={commitOnBlur}
        />
        <button
          type="button"
          className="combo-toggle"
          aria-label={`Show all: ${label}`}
          aria-expanded={open}
          aria-controls={listId}
          tabIndex={-1}
          disabled={disabled}
          // mousedown keeps the focus in the input, so its blur does not close the list.
          onMouseDown={(e) => {
            e.preventDefault();
            if (open && !typed) close();
            else {
              inputRef.current?.focus();
              openAll();
            }
          }}
        >
          <span aria-hidden="true">{'\u25BE'}</span>
        </button>
        {open &&
          createPortal(
            <ul
              id={listId}
              ref={listRef}
              role="listbox"
              aria-label={label}
              className="combo-list"
              style={place}
              // mousedown on the list (its scrollbar too) keeps the focus in the input.
              onMouseDown={(e) => e.preventDefault()}
            >
              {shown.length === 0 && (
                <li className="combo-empty" role="presentation">
                  No match
                </li>
              )}
              {shown.map((o, i) => (
                <li
                  key={o.value}
                  id={optionId(i)}
                  role="option"
                  aria-selected={o.value === value}
                  data-active={i === index ? 'true' : undefined}
                  className={i === index ? 'combo-option is-active' : 'combo-option'}
                  title={o.label}
                  // mousedown runs before the input's blur closes the list.
                  onMouseDown={(e) => {
                    e.preventDefault();
                    choose(o);
                  }}
                >
                  {o.label}
                  {o.hint !== undefined && <span className="combo-hint"> {o.hint}</span>}
                </li>
              ))}
            </ul>,
            document.body,
          )}
      </span>
    </div>
  );
}
