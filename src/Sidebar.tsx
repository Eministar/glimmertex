import { TreeView, TreeViewItem } from '@winonweb/react';
import { useState, type ReactNode } from 'react';
import { basename, type Heading, type TreeNode } from './api';
import { Icon } from './icons';

const TEXT_FILES = /\.(tex|bib|sty|cls|txt|md|bst|ltx|def|cfg|csv|dat|tikz|pgf|bbx|cbx|lbx|ldf|clo|ist|fd|lco|json|yml|yaml|gitignore|py|r)$/i;

interface Props {
  name: string | null;
  tree: TreeNode[];
  active: string | null;
  main: string | null;
  headings: Heading[];
  onOpen: (path: string, line?: number) => void;
  onNewFile: () => void;
  view: 'files' | 'commit';
  onView: (view: 'files' | 'commit') => void;
  changes: number;
  commit: ReactNode;
}

export function Sidebar({ name, tree, active, main, headings, onOpen, onNewFile, view, onView, changes, commit }: Props) {
  const [expanded, setExpanded] = useState<Set<string>>(new Set());

  const toggle = (path: string, open: boolean) => setExpanded((old) => {
    const next = new Set(old);
    if (open) next.add(path); else next.delete(path);
    return next;
  });

  const item = (node: TreeNode) => (
    <TreeViewItem key={node.path} value={node.path} expanded={expanded.has(node.path)} selected={node.path === active}>
      <span className={!node.dir && !TEXT_FILES.test(node.name) ? 'file muted' : 'file'} title={node.path}>
        {node.name}
        {node.path === main && <span className="badge" title="Hauptdatei: wird kompiliert">main</span>}
      </span>
      {node.children.map(item)}
    </TreeViewItem>
  );

  const find = (nodes: TreeNode[], path: string): TreeNode | undefined => {
    for (const node of nodes) {
      const hit = node.path === path ? node : find(node.children, path);
      if (hit) return hit;
    }
  };

  return (
    <aside className="sidebar">
      <div className="side-tabs" role="tablist">
        <button role="tab" aria-selected={view === 'files'} onClick={() => onView('files')}>Projekt</button>
        <button role="tab" aria-selected={view === 'commit'} onClick={() => onView('commit')}>Commit{changes > 0 && <span className="badge">{changes}</span>}</button>
      </div>
      {view === 'commit' ? commit : (<>
      <header className="pane-head">
        <span className="pane-title" title={name ?? ''}>{name ?? 'Projekt'}</span>
        <button className="icon-button" title="Neue Datei" onClick={onNewFile} disabled={!name}><Icon name="plus" /></button>
      </header>
      <div className="files">
        <TreeView
          aria-label="Projektdateien"
          onExpanding={(e) => toggle(e.detail.item.value!, true)}
          onCollapsed={(e) => toggle(e.detail.item.value!, false)}
          onItemInvoked={(e) => {
            const path = e.detail.item.value!;
            const node = find(tree, path);
            if (node?.dir) toggle(path, !expanded.has(path));
            else if (node && TEXT_FILES.test(node.name)) onOpen(path);
          }}
        >
          {tree.map(item)}
        </TreeView>
      </div>
      <header className="pane-head outline-head"><span className="pane-title">Gliederung</span></header>
      <nav className="outline">
        {headings.length === 0 && <p className="empty">Keine Überschriften.</p>}
        {headings.map((h, i) => {
          const top = Math.min(...headings.map((x) => x.level));
          return (
            <button key={i} style={{ paddingInlineStart: 12 + (h.level - top) * 12 }}
              title={`${basename(h.file)}, Zeile ${h.line}`} onClick={() => onOpen(h.file, h.line)}>
              {h.title.replace(/\\[a-zA-Z]+\*?|[{}]/g, '').trim() || '(ohne Titel)'}
            </button>
          );
        })}
      </nav>
      </>)}
    </aside>
  );
}
