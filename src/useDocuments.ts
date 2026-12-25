// Offene Dateien: Tabs, automatisches Speichern, Konflikte mit externen Änderungen.
import { openSearchPanel } from '@codemirror/search';
import type { EditorState } from '@codemirror/state';
import { EditorView } from '@codemirror/view';
import { useCallback, useRef, useState } from 'react';
import { api, basename, type Symbols } from './api';
import { createState, goToLine } from './editor';

interface Doc {
  path: string;
  state: EditorState;
  mtime: number;
  crlf: boolean;
  bom: boolean;
  /** Zähler statt Textvergleich: gespeichert ist, wenn beide gleich sind. */
  version: number;
  saved: number;
  scroll: number;
  queue: Promise<void>;
  timer?: number;
}

export interface Tab { path: string; dirty: boolean; crlf: boolean; bom: boolean }

export interface Handlers {
  onSaved: () => void;
  onError: (message: string) => void;
  onConflict: (name: string) => Promise<'overwrite' | 'reload' | 'cancel'>;
}

const AUTOSAVE_MS = 800;

export function useDocuments(handlers: Handlers) {
  const docs = useRef(new Map<string, Doc>());
  const view = useRef<EditorView | null>(null);
  const activeRef = useRef<string | null>(null);
  const symbols = useRef<Symbols>({ labels: [], citations: [] });
  const events = useRef(handlers);
  events.current = handlers;
  const [tabs, setTabs] = useState<Tab[]>([]);
  const [active, setActive] = useState<string | null>(null);
  const [cursor, setCursor] = useState({ line: 1, column: 1 });

  const publish = useCallback(() => {
    setTabs([...docs.current.values()].map((d) => ({ path: d.path, dirty: d.version !== d.saved, crlf: d.crlf, bom: d.bom })));
    setActive(activeRef.current);
  }, []);

  /** Der Editor hält den aktuellen Stand des aktiven Tabs. */
  const stash = () => {
    const doc = activeRef.current ? docs.current.get(activeRef.current) : undefined;
    if (doc && view.current) {
      doc.state = view.current.state;
      doc.scroll = view.current.scrollDOM.scrollTop;
    }
  };

  const show = (path: string | null) => {
    stash();
    activeRef.current = path;
    const doc = path ? docs.current.get(path) : undefined;
    if (doc && view.current) {
      view.current.setState(doc.state);
      const head = doc.state.selection.main.head;
      const line = doc.state.doc.lineAt(head);
      setCursor({ line: line.number, column: head - line.from + 1 });
      requestAnimationFrame(() => { if (view.current && activeRef.current === path) view.current.scrollDOM.scrollTop = doc.scroll; });
    }
    publish();
  };

  const write = async (doc: Doc) => {
    if (doc.version === doc.saved) return;
    if (activeRef.current === doc.path) stash();
    const version = doc.version;
    const text = doc.state.doc.toString();
    try {
      doc.mtime = await api.writeFile(doc.path, text, doc.crlf, doc.bom, doc.mtime);
    } catch (error) {
      if (error !== 'CONFLICT') throw error;
      const choice = await events.current.onConflict(basename(doc.path));
      if (choice === 'reload') { await reload(doc); return; }
      if (choice === 'cancel') throw new Error(`„${basename(doc.path)}“ wurde nicht gespeichert.`);
      doc.mtime = await api.writeFile(doc.path, text, doc.crlf, doc.bom, null);
    }
    doc.saved = version;
    publish();
    events.current.onSaved();
  };

  /** Schreibvorgänge einer Datei laufen nacheinander. */
  const save = (doc: Doc) => {
    window.clearTimeout(doc.timer);
    const next = doc.queue.then(() => write(doc));
    doc.queue = next.catch(() => {});
    return next;
  };

  const changed = (path: string) => () => {
    const doc = docs.current.get(path);
    if (!doc) return;
    const wasClean = doc.version === doc.saved;
    doc.version += 1;
    window.clearTimeout(doc.timer);
    doc.timer = window.setTimeout(() => save(doc).catch((e) => events.current.onError(String(e))), AUTOSAVE_MS);
    if (wasClean) publish();
  };

  const newState = (path: string, content: string) => createState(content, () => symbols.current, changed(path), (line, column) => setCursor({ line, column }));

  const reload = async (doc: Doc) => {
    const file = await api.readFile(doc.path);
    const selection = (activeRef.current === doc.path ? view.current?.state : doc.state)?.selection.main.head ?? 0;
    doc.state = newState(doc.path, file.content);
    doc.state = doc.state.update({ selection: { anchor: Math.min(selection, doc.state.doc.length) } }).state;
    Object.assign(doc, { mtime: file.mtime, crlf: file.crlf, bom: file.bom, saved: doc.version });
    if (activeRef.current === doc.path) view.current?.setState(doc.state);
    publish();
  };

  const open = async (path: string, line?: number) => {
    if (!docs.current.has(path)) {
      const file = await api.readFile(path);
      // Während des Lesens kann dieselbe Datei schon geöffnet worden sein.
      if (!docs.current.has(path)) {
        docs.current.set(path, {
          path, state: newState(path, file.content), mtime: file.mtime, crlf: file.crlf, bom: file.bom,
          version: 0, saved: 0, scroll: 0, queue: Promise.resolve(),
        });
      }
    }
    if (activeRef.current !== path) show(path);
    if (line !== undefined) requestAnimationFrame(() => view.current && goToLine(view.current, line));
    else view.current?.focus();
  };

  const saveAll = async () => {
    for (const doc of docs.current.values()) await save(doc);
  };

  const close = async (path: string) => {
    const doc = docs.current.get(path);
    if (!doc) return;
    await save(doc);
    const paths = [...docs.current.keys()];
    const index = paths.indexOf(path);
    if (activeRef.current === path) show(paths[index + 1] ?? paths[index - 1] ?? null);
    docs.current.delete(path);
    publish();
  };

  const closeAll = async () => {
    await saveAll();
    docs.current.clear();
    activeRef.current = null;
    publish();
  };

  /** Übernimmt externe Änderungen für Dateien ohne eigene ungespeicherte Änderungen. */
  const refresh = async () => {
    for (const doc of docs.current.values()) {
      if (doc.version !== doc.saved) continue;
      await doc.queue;
      const file = await api.readFile(doc.path).catch(() => null);
      if (file && file.mtime !== doc.mtime && doc.version === doc.saved) await reload(doc);
    }
  };

  const attach = useCallback((element: HTMLDivElement | null) => {
    if (element && !view.current) {
      view.current = new EditorView({ parent: element });
      const doc = activeRef.current ? docs.current.get(activeRef.current) : undefined;
      if (doc) view.current.setState(doc.state);
    } else if (!element && view.current) {
      view.current.destroy();
      view.current = null;
    }
  }, []);

  const openSearch = () => { if (view.current) openSearchPanel(view.current); };

  return { cursor, tabs, active, activeRef, view, symbols, attach, open, show, close, closeAll, saveAll, refresh, openSearch };
}
