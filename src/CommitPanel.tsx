// Commit-Fenster wie in IntelliJ: Änderungen ankreuzen, Nachricht, Commit (und Push).
import { Button, MenuFlyout, MenuFlyoutItem } from '@winonweb/react';
import { useState } from 'react';
import { api, basename } from './api';
import { Icon } from './icons';
import type { Git } from './useGit';

interface Props {
  git: Git;
  onDiff: (path: string) => void;
  onOpen: (path: string) => void;
  confirm: (heading: string, body: string, action: string) => Promise<boolean>;
}

export function CommitPanel({ git, onDiff, onOpen, confirm }: Props) {
  // Gemerkt wird, was abgewählt ist: neue Änderungen sind dann automatisch dabei.
  const [excluded, setExcluded] = useState<Set<string>>(new Set());
  const [message, setMessage] = useState('');
  const [amend, setAmend] = useState(false);
  const status = git.status;

  if (!status) return <p className="empty">Lade …</p>;
  if (!status.installed) {
    return (
      <div className="git-setup">
        <p>Git ist auf diesem Computer noch nicht installiert.</p>
        <Button appearance="accent" onClick={() => void git.run('Git einrichten', async () => { await confirm('Git installieren', await api.gitSetup(), 'OK'); })}>Git installieren</Button>
        <Button onClick={() => void git.refresh()}>Erneut suchen</Button>
      </div>
    );
  }
  if (!status.root) {
    return (
      <div className="git-setup">
        <p>Dieser Ordner wird noch nicht versioniert.</p>
        <Button appearance="accent" onClick={() => void git.run('Repository anlegen', () => api.gitSync('init'))}>Git-Repository anlegen</Button>
      </div>
    );
  }

  const changes = status.changes;
  const conflicts = changes.filter((c) => c.kind === 'Konflikt');
  const selected = changes.filter((c) => !excluded.has(c.path));
  const paths = selected.flatMap((c) => (c.old ? [c.path, c.old] : [c.path]));
  const toggle = (list: string[], on: boolean) => setExcluded((old) => {
    const next = new Set(old);
    list.forEach((p) => (on ? next.delete(p) : next.add(p)));
    return next;
  });
  const canCommit = !git.busy && !!message.trim() && !conflicts.length && (paths.length > 0 || amend || status.merging);

  const commit = async (push: boolean) => {
    if (!canCommit) return;
    const ok = await git.run('Commit', () => api.gitCommit(paths, message, amend));
    if (!ok) return;
    setMessage('');
    setAmend(false);
    if (push) await git.run('Push', () => api.gitSync('push'));
  };

  const rollback = async (files: string[]) => {
    if (!files.length) return;
    const what = files.length === 1 ? `„${basename(files[0])}“` : `${files.length} Dateien`;
    if (await confirm('Änderungen verwerfen?', `${what} wird auf den letzten Commit zurückgesetzt. Neue Dateien werden gelöscht. Das lässt sich nicht rückgängig machen.`, 'Verwerfen')) {
      await git.run('Verwerfen', () => api.gitRollback(files));
    }
  };

  const root = status.root;
  return (
    <div className="commit">
      {status.merging && (
        <div className="merge-note">
          <span>{conflicts.length ? 'Merge mit Konflikten' : 'Merge: bitte committen'}</span>
          <Button onClick={() => void git.run('Merge abbrechen', () => api.gitBranch('abort', 'HEAD'))}>Abbrechen</Button>
        </div>
      )}
      <label className="change all">
        <input type="checkbox" checked={changes.length > 0 && selected.length === changes.length} disabled={!changes.length}
          onChange={(e) => toggle(changes.map((c) => c.path), e.target.checked)} />
        <span className="change-name">{changes.length} {changes.length === 1 ? 'Änderung' : 'Änderungen'}</span>
        <button className="icon-button" title="Ausgewählte verwerfen" disabled={!selected.length} onClick={(e) => { e.preventDefault(); void rollback(selected.map((c) => c.path)); }}><Icon name="undo" /></button>
        <button className="icon-button" title="Neu einlesen" onClick={(e) => { e.preventDefault(); void git.refresh(); }}><Icon name="refresh" /></button>
      </label>
      <ul className="changes">
        {changes.map((c) => (
          <li key={c.path} className="change">
            <input type="checkbox" aria-label={c.path} checked={!excluded.has(c.path)} onChange={(e) => toggle([c.path], e.target.checked)} />
            <button className="change-name" data-kind={c.kind} title={`${c.path} (${c.kind})`} onClick={() => onDiff(c.path)}>
              {basename(c.path)} <span className="change-dir">{c.path.slice(0, -basename(c.path).length)}</span>
            </button>
            {c.kind === 'Konflikt' ? (
              <>
                <button className="icon-button" id={`conflict-${c.path}`} title="Konflikt lösen"><Icon name="branch" /></button>
                <MenuFlyout anchor={`conflict-${c.path}`} placement="bottom-end" label="Konflikt lösen">
                  <MenuFlyoutItem onClick={() => onOpen(`${root}/${c.path}`)}>Datei öffnen und selbst lösen</MenuFlyoutItem>
                  <MenuFlyoutItem onClick={() => void git.run('Als gelöst markieren', () => api.gitResolve(c.path, 'done'))}>Als gelöst markieren</MenuFlyoutItem>
                  <MenuFlyoutItem onClick={() => void git.run('Meine Fassung', () => api.gitResolve(c.path, 'ours'))}>Meine Fassung nehmen</MenuFlyoutItem>
                  <MenuFlyoutItem onClick={() => void git.run('Deren Fassung', () => api.gitResolve(c.path, 'theirs'))}>Deren Fassung nehmen</MenuFlyoutItem>
                </MenuFlyout>
              </>
            ) : (
              <button className="icon-button" title="Änderungen verwerfen" onClick={() => void rollback([c.path])}><Icon name="undo" /></button>
            )}
          </li>
        ))}
      </ul>
      <div className="commit-box">
        <label className="amend"><input type="checkbox" checked={amend} onChange={(e) => setAmend(e.target.checked)} /> Letzten Commit ändern (Amend)</label>
        <textarea aria-label="Commit-Nachricht" placeholder="Commit-Nachricht" value={message} onChange={(e) => setMessage(e.target.value)}
          onKeyDown={(e) => { if ((e.ctrlKey || e.metaKey) && e.key === 'Enter') { e.preventDefault(); e.stopPropagation(); void commit(false); } }} />
        <div className="commit-buttons">
          <Button appearance="accent" disabled={!canCommit} onClick={() => void commit(false)}>Commit</Button>
          <Button disabled={!canCommit} onClick={() => void commit(true)}>Commit und Push</Button>
        </div>
      </div>
    </div>
  );
}
