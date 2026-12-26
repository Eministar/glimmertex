// Vergleich nebeneinander: links der alte, rechts der neue Stand.
import { MergeView } from '@codemirror/merge';
import { EditorState } from '@codemirror/state';
import { EditorView, lineNumbers } from '@codemirror/view';
import { useEffect, useRef } from 'react';
import { Icon } from './icons';

export interface DiffData { title: string; path: string; before: string; after: string }

interface Props {
  diff: DiffData;
  onClose: () => void;
  onOpen: () => void;
}

const extensions = [lineNumbers(), EditorView.lineWrapping, EditorState.readOnly.of(true), EditorView.editable.of(false)];

export function DiffView({ diff, onClose, onOpen }: Props) {
  const host = useRef<HTMLDivElement>(null);
  useEffect(() => {
    const view = new MergeView({
      parent: host.current!,
      a: { doc: diff.before, extensions },
      b: { doc: diff.after, extensions },
      collapseUnchanged: { margin: 3, minSize: 6 },
    });
    return () => view.destroy();
  }, [diff]);
  const close = useRef(onClose);
  close.current = onClose;
  useEffect(() => {
    const keys = (e: KeyboardEvent) => { if (e.key === 'Escape') close.current(); };
    window.addEventListener('keydown', keys);
    return () => window.removeEventListener('keydown', keys);
  }, []);
  return (
    <div className="diff">
      <header className="pane-head">
        <span className="pane-title" title={diff.path}>{diff.title}</span>
        <button className="icon-button" title="Datei öffnen" onClick={onOpen}><Icon name="open" /></button>
        <button className="icon-button" title="Vergleich schließen (Esc)" onClick={onClose}><Icon name="close" /></button>
      </header>
      <div className="diff-body" ref={host} />
    </div>
  );
}
