// Git-Zustand des Projekts. Jede Aktion speichert vorher und lädt danach neu.
import { useCallback, useRef, useState } from 'react';
import { api, type GitCommit, type GitStatus } from './api';

export interface GitHooks {
  before: () => Promise<void>;
  after: () => Promise<void>;
  onError: (error: unknown) => void;
  onStatus: (text: string) => void;
}

export function useGit(hooks: GitHooks) {
  const events = useRef(hooks);
  events.current = hooks;
  const [status, setStatus] = useState<GitStatus | null>(null);
  const [commits, setCommits] = useState<GitCommit[]>([]);
  const [busy, setBusy] = useState<string | null>(null);
  const running = useRef(false);
  const logOpen = useRef(false);

  const refresh = useCallback(async () => {
    try {
      const next = await api.gitStatus();
      setStatus(next);
      if (next.root && logOpen.current) setCommits(await api.gitLog());
      return next;
    } catch (e) {
      events.current.onError(e);
      return null;
    }
  }, []);

  const showLog = useCallback((open: boolean) => {
    logOpen.current = open;
    if (open) void refresh();
  }, [refresh]);

  /** Liefert true, wenn alles geklappt hat. */
  const run = async (label: string, action: () => Promise<unknown>) => {
    if (running.current) return false;
    running.current = true;
    setBusy(label);
    try {
      await events.current.before();
      await action();
      events.current.onStatus(`${label}: fertig`);
      return true;
    } catch (e) {
      events.current.onStatus(`${label}: fehlgeschlagen`);
      events.current.onError(e);
      return false;
    } finally {
      // Auch nach Fehlern kann sich etwas geändert haben (Merge-Konflikt).
      await events.current.after();
      await refresh();
      running.current = false;
      setBusy(null);
    }
  };

  return { status, commits, busy, refresh, showLog, run };
}

export type Git = ReturnType<typeof useGit>;
