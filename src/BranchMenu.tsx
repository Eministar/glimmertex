// Zweig-Menü in der Befehlsleiste: aktualisieren, pushen, wechseln, mergen.
import { DropDownButton, MenuFlyout, MenuFlyoutItem, MenuFlyoutSeparator, MenuFlyoutSubItem } from '@winonweb/react';
import { useState } from 'react';
import { api, type GitBranches } from './api';
import { Icon } from './icons';
import type { Git } from './useGit';

interface Props {
  git: Git;
  mod: string;
  onCommit: () => void;
  onNewBranch: () => void;
  onError: (e: unknown) => void;
}

export function BranchMenu({ git, mod, onCommit, onNewBranch, onError }: Props) {
  const [branches, setBranches] = useState<GitBranches>({ local: [], remote: [] });
  const status = git.status;
  if (!status?.root) return null;
  const load = () => api.gitBranches().then(setBranches).catch(onError);
  const act = (label: string, action: string, name: string) => void git.run(label, () => api.gitBranch(action, name)).then(load);
  const current = status.branch === '(detached)' ? 'Kein Zweig' : status.branch;
  return (
    <DropDownButton title="Git: Zweige" onPointerEnter={load} onFocus={load}>
      <Icon name="branch" /> <span className="branch-name">{git.busy ?? current}</span>
      {status.behind > 0 && <span className="sync-count">↓{status.behind}</span>}
      {status.ahead > 0 && <span className="sync-count">↑{status.ahead}</span>}
      <MenuFlyout slot="flyout" label="Git">
        <MenuFlyoutItem accelerator={`${mod}T`} onClick={() => void git.run('Aktualisieren', () => api.gitSync('pull')).then(load)}>Projekt aktualisieren (Pull)</MenuFlyoutItem>
        <MenuFlyoutItem onClick={() => void git.run('Fetch', () => api.gitSync('fetch')).then(load)}>Fetch</MenuFlyoutItem>
        <MenuFlyoutItem accelerator={`${mod}K`} onClick={onCommit}>Commit …</MenuFlyoutItem>
        <MenuFlyoutItem onClick={() => void git.run('Push', () => api.gitSync('push'))}>Push</MenuFlyoutItem>
        <MenuFlyoutSeparator />
        <MenuFlyoutItem onClick={onNewBranch}>Neuer Zweig …</MenuFlyoutItem>
        {branches.local.map((b) => b === status.branch
          ? <MenuFlyoutItem key={b} disabled>✓ {b}</MenuFlyoutItem>
          : (
            <MenuFlyoutSubItem key={b} text={b}>
              <MenuFlyoutItem onClick={() => act('Wechseln', 'checkout', b)}>Auschecken</MenuFlyoutItem>
              <MenuFlyoutItem onClick={() => act('Merge', 'merge', b)}>In „{current}“ mergen</MenuFlyoutItem>
              <MenuFlyoutItem onClick={() => act('Löschen', 'delete', b)}>Löschen</MenuFlyoutItem>
            </MenuFlyoutSubItem>
          ))}
        {branches.remote.length > 0 && <MenuFlyoutSeparator />}
        {branches.remote.map((b) => (
          <MenuFlyoutSubItem key={b} text={b}>
            <MenuFlyoutItem onClick={() => act('Wechseln', 'track', b)}>Auschecken</MenuFlyoutItem>
            <MenuFlyoutItem onClick={() => act('Merge', 'merge', b)}>In „{current}“ mergen</MenuFlyoutItem>
          </MenuFlyoutSubItem>
        ))}
      </MenuFlyout>
    </DropDownButton>
  );
}
