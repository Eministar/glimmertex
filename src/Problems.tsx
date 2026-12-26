import type { ReactNode } from 'react';
import { basename, type Diagnostic } from './api';

interface Props {
  diagnostics: Diagnostic[];
  log: string;
  status: string;
  open: boolean;
  view: 'problems' | 'log' | 'git';
  /** Git-Log; fehlt, wenn der Ordner kein Repository ist. */
  git?: ReactNode;
  onToggle: (open: boolean) => void;
  onView: (view: 'problems' | 'log' | 'git') => void;
  onJump: (diagnostic: Diagnostic) => void;
  /** Angaben rechts in der Statusleiste. */
  children?: ReactNode;
}

const ORDER = { error: 0, warning: 1, box: 2 };
const LABEL = { error: 'Fehler', warning: 'Warnung', box: 'Satz' };

export function Problems({ diagnostics, log, status, open, view, onToggle, onView, onJump, git, children }: Props) {
  const count = (s: Diagnostic['severity']) => diagnostics.filter((d) => d.severity === s).length;
  const select = (next: 'problems' | 'log' | 'git') => { onView(next); onToggle(!open || view !== next); };
  return (
    <section className="problems" data-open={open}>
      <header className="problems-head">
        <button aria-pressed={open && view === 'problems'} onClick={() => select('problems')}>
          Probleme
          <span className="count error" data-zero={!count('error')}>{count('error')} Fehler</span>
          <span className="count warning" data-zero={!count('warning')}>{count('warning')} {count('warning') === 1 ? 'Warnung' : 'Warnungen'}</span>
        </button>
        <button aria-pressed={open && view === 'log'} onClick={() => select('log')}>Log</button>
        {git && <button aria-pressed={open && view === 'git'} onClick={() => select('git')}>Git</button>}
        <span className="status" role="status">{status}</span>
        <span className="file-info">{children}</span>
      </header>
      {open && view === 'problems' && (
        <ul className="problem-list">
          {diagnostics.length === 0 && <li className="empty">Keine Probleme.</li>}
          {[...diagnostics].sort((a, b) => ORDER[a.severity] - ORDER[b.severity]).map((d, i) => (
            <li key={i}>
              <button onClick={() => onJump(d)} disabled={!d.file}>
                <span className={`severity ${d.severity}`}>{LABEL[d.severity]}</span>
                <span className="message">{d.message}</span>
                <span className="place">{d.file && basename(d.file)}{d.line ? `:${d.line}` : ''}</span>
              </button>
            </li>
          ))}
        </ul>
      )}
      {open && view === 'git' && git}
      {open && view === 'log' && (
        <pre className="log" ref={(el) => { if (el) el.scrollTop = el.scrollHeight; }}>{log || 'Noch kein Log.'}</pre>
      )}
    </section>
  );
}
