import {
  Button, ContentDialog, DropDownButton, GridSplitter, InfoBar, MenuFlyout, MenuFlyoutItem,
  MenuFlyoutSeparator, MenuFlyoutSubItem, ProgressBar, ProgressRing, TextBox, type WinContentDialog,
} from '@winonweb/react';
import { listen } from '@tauri-apps/api/event';
import { getCurrentWindow } from '@tauri-apps/api/window';
import { useCallback, useEffect, useRef, useState, type ReactNode } from 'react';
import { flushSync } from 'react-dom';
import {
  api, basename, type Diagnostic, type ProjectInfo, type Structure, type SystemInfo, type TexInfo,
} from './api';
import { BranchMenu } from './BranchMenu';
import { CommitPanel } from './CommitPanel';
import { DiffView, type DiffData } from './DiffView';
import { GitLog } from './GitLog';
import { useGit } from './useGit';
import { insertBlock, wrap } from './editor';
import { Icon } from './icons';
import { PdfView, type Highlight } from './PdfView';
import { Problems } from './Problems';
import { ACCENTS, savedTheme, setAccent, setTheme, store, stored, type Theme } from './settings';
import { Sidebar } from './Sidebar';
import { TitleBar } from './TitleBar';
import { useDocuments } from './useDocuments';

const ENGINES = [['auto', 'Automatisch'], ['pdflatex', 'pdfLaTeX'], ['xelatex', 'XeLaTeX'], ['lualatex', 'LuaLaTeX']] as const;
const TEMPLATES = [['artikel', 'Artikel'], ['seminararbeit', 'Seminararbeit'], ['jugend-forscht', 'Jugend forscht']] as const;
const EMPTY: Structure = { main: null, pdf: null, headings: [], symbols: { labels: [], citations: [] } };

interface Question {
  heading: string;
  body?: ReactNode;
  label?: string;
  placeholder?: string;
  primary: string;
  secondary?: string;
  close: string;
}

export function App() {
  const [project, setProject] = useState<ProjectInfo | null>(null);
  const [structure, setStructure] = useState<Structure>(EMPTY);
  const [tex, setTex] = useState<TexInfo | null>(null);
  const [system, setSystem] = useState<SystemInfo | null>(null);
  const [engine, setEngine] = useState(() => stored('engine', 'auto'));
  const [auto, setAuto] = useState(() => stored('auto', 'off') === 'on');
  const [shellEscape, setShellEscape] = useState(false);
  const [theme, setThemeState] = useState<Theme>(savedTheme);
  const [accent, setAccentState] = useState(() => stored('accent', 'system'));
  const [autoUpdate, setAutoUpdate] = useState(() => stored('update', 'on') === 'on');
  const [update, setUpdate] = useState<string | null>(null);
  const [installing, setInstalling] = useState(false);
  const [compiling, setCompiling] = useState(false);
  /** Letzte Zeile der laufenden TeX-Installation, sonst null. */
  const [texStep, setTexStep] = useState<string | null>(null);
  const [diagnostics, setDiagnostics] = useState<Diagnostic[]>([]);
  const [log, setLog] = useState('');
  const [status, setStatus] = useState('Bereit');
  const [pdf, setPdf] = useState<{ path: string | null; version: number }>({ path: null, version: 0 });
  const [highlight, setHighlight] = useState<Highlight | null>(null);
  const [panel, setPanel] = useState<{ open: boolean; view: 'problems' | 'log' | 'git' }>({ open: false, view: 'problems' });
  const [error, setError] = useState<string | null>(null);
  const [question, setQuestion] = useState<Question | null>(null);
  const fileName = useRef('');
  const dialog = useRef<WinContentDialog>(null);
  const [dialogKey, setDialogKey] = useState(0);
  const compilingRef = useRef(false);
  const [side, setSide] = useState<'files' | 'commit'>('files');
  const [diff, setDiff] = useState<DiffData | null>(null);
  const again = useRef(false);

  const report = useCallback((e: unknown) => setError(e instanceof Error ? e.message : String(e)), []);

  const choose = async (next: Question) => {
    flushSync(() => { setQuestion(next); setDialogKey((k) => k + 1); });
    return dialog.current!.show();
  };
  const ask = async (next: Question) => (await choose(next)) === 'primary';

  const documents = useDocuments({
    onError: report,
    onSaved: () => { void refreshStructure(); void git.refresh(); if (autoRef.current) void compile(); },
    onConflict: async (name) => {
      const result = await choose({
        heading: `„${name}“ wurde außerhalb geändert`,
        body: 'Überschreiben ersetzt die Datei auf der Festplatte durch deine Fassung. Neu laden verwirft deine letzten Änderungen.',
        primary: 'Überschreiben',
        secondary: 'Neu laden',
        close: 'Abbrechen',
      });
      return result === 'primary' ? 'overwrite' : result === 'secondary' ? 'reload' : 'cancel';
    },
  });
  const { active, activeRef, view, tabs } = documents;
  const autoRef = useRef(auto);
  autoRef.current = auto;

  const refreshStructure = async () => {
    try {
      const next = await api.structure(activeRef.current);
      documents.symbols.current = next.symbols;
      setStructure(next);
      return next;
    } catch (e) {
      report(e);
      return null;
    }
  };

  const openFile = (path: string, line?: number) => {
    setDiff(null);
    return documents.open(path, line).catch(report);
  };

  const git = useGit({
    before: () => documents.saveAll(),
    after: async () => {
      setDiff(null);
      await documents.refresh().catch(report);
      await api.listTree().then((tree) => setProject((old) => old && { ...old, tree })).catch(() => {});
      await refreshStructure();
    },
    onError: report,
    onStatus: setStatus,
  });

  const showDiff = async (path: string, commit: string | null = null) => {
    try {
      await documents.saveAll();
      const texts = await api.gitDiff(path, commit);
      setDiff({ ...texts, path, title: `${basename(path)}: ${commit ? commit.slice(0, 7) : 'lokale Änderungen'}` });
    } catch (e) {
      report(e);
    }
  };

  const showCommit = () => { setSide('commit'); void git.refresh(); };

  const showProject = async (info: ProjectInfo | null) => {
    if (!info) return;
    setError(null);
    setProject(info);
    setDiagnostics([]);
    setLog('');
    setStatus('Bereit');
    setDiff(null);
    if (info.open_file) await documents.open(info.open_file);
    void git.refresh();
    const next = await refreshStructure();
    setPdf((old) => ({ path: next?.pdf ?? null, version: old.version + 1 }));
  };

  /** Vor jedem Projektwechsel alles speichern und Tabs schließen. */
  const switchProject = async (load: () => Promise<ProjectInfo | null>) => {
    if (compilingRef.current) { setError('Bitte zuerst das Kompilieren abwarten oder abbrechen.'); return; }
    try {
      await documents.saveAll();
      const info = await load();
      if (!info) return;
      await documents.closeAll();
      await showProject(info);
    } catch (e) {
      report(e);
    }
  };

  const openDialog = (folder: boolean) => switchProject(() => api.openDialog(folder));
  const fromTemplate = (id: string) => switchProject(() => api.newFromTemplate(id));

  const save = () => documents.saveAll().then(() => setStatus('Gespeichert')).catch(report);

  const compile = async () => {
    if (compilingRef.current) { again.current = true; return; }
    if (!activeRef.current && !project) return;
    const info = await api.detectTex();
    setTex(info);
    if (!info.ready) return;
    compilingRef.current = true;
    setCompiling(true);
    setStatus('Kompiliere …');
    const started = performance.now();
    try {
      await documents.saveAll();
      // Das eigene Speichern soll keinen zweiten Lauf auslösen.
      again.current = false;
      const result = await api.compile(activeRef.current, engine, shellEscape);
      setDiagnostics(result.diagnostics);
      setLog(result.log);
      if (result.cancelled) {
        setStatus('Abgebrochen');
      } else {
        const seconds = ((performance.now() - started) / 1000).toFixed(1).replace('.', ',');
        setStatus(`${result.ok ? 'Fertig' : 'Fehlgeschlagen'}: ${basename(result.root_file)} · ${result.engine} · ${seconds} s`);
        if (result.pdf) setPdf((old) => ({ path: result.pdf, version: old.version + 1 }));
        if (!result.ok) setPanel({ open: true, view: 'problems' });
      }
      await refreshStructure();
      void git.refresh();
      const tree = await api.listTree();
      setProject((old) => old && { ...old, tree });
    } catch (e) {
      setStatus('Fehlgeschlagen');
      report(e);
    } finally {
      compilingRef.current = false;
      setCompiling(false);
      if (again.current) { again.current = false; if (autoRef.current) window.setTimeout(() => actions.current.compile()); }
    }
  };

  const exportPdf = async () => {
    if (!pdf.path) return;
    try {
      const target = await api.exportPdf(pdf.path);
      if (target) setStatus(`Exportiert nach ${target}`);
    } catch (e) {
      report(e);
    }
  };

  const showInPdf = async () => {
    const editor = view.current;
    if (!editor || !activeRef.current || !pdf.path) return;
    const head = editor.state.selection.main.head;
    const line = editor.state.doc.lineAt(head);
    try {
      const at = await api.syncForward(activeRef.current, line.number, head - line.from + 1, pdf.path);
      setHighlight({ ...at, key: Date.now() });
    } catch (e) {
      report(e);
    }
  };

  const showSource = async (page: number, x: number, y: number) => {
    if (!pdf.path) return;
    try {
      const at = await api.syncInverse(pdf.path, page, x, y);
      await openFile(at.file, at.line);
    } catch (e) {
      report(e);
    }
  };

  const newFile = async () => {
    fileName.current = '';
    const ok = await ask({ heading: 'Neue Datei', primary: 'Anlegen', close: 'Abbrechen', body: 'text', label: 'Dateiname', placeholder: 'kapitel.tex' });
    const name = fileName.current.trim();
    if (!ok || !name) return;
    try {
      const path = await api.createFile(/\.\w+$/.test(name) ? name : `${name}.tex`);
      const tree = await api.listTree();
      setProject((old) => old && { ...old, tree });
      await openFile(path);
    } catch (e) {
      report(e);
    }
  };

  /** `manual`: auch "nichts Neues" und Fehler melden. */
  const checkUpdate = async (manual: boolean) => {
    try {
      const found = await api.checkUpdate();
      setUpdate(found?.version ?? null);
      if (manual && !found) setStatus('GlimmerTeX ist aktuell');
    } catch (e) {
      if (manual) report(e);
    }
  };

  const installUpdate = async () => {
    setInstalling(true);
    try {
      await documents.saveAll();
      await api.installUpdate();
    } catch (e) {
      report(e);
      setInstalling(false);
    }
  };

  const installTex = async (files: string[] = []) => {
    setTexStep('Wird vorbereitet …');
    setError(null);
    try {
      await api.installTex(files);
      setTex(await api.detectTex());
      setStatus('TeX ist eingerichtet');
      setTexStep(null);
      void actions.current.compile();
    } catch (e) {
      setTexStep(null);
      report(e);
      setTex(await api.detectTex());
    }
  };

  // Dateien, die TeX beim letzten Lauf nicht gefunden hat.
  const missing = [...new Set(diagnostics.flatMap((d) => {
    const file = /File `([^']+)' not found/.exec(d.message)?.[1];
    return file && /\.(sty|cls|def|fd|bst|cfg|bbx|cbx|ldf)$/.test(file) ? [file] : [];
  }))];

  const toggleShellEscape = async () => {
    if (shellEscape) { setShellEscape(false); return; }
    setShellEscape(await ask({
      heading: 'Shell Escape einschalten?',
      body: 'Damit darf ein LaTeX-Dokument beliebige Programme auf deinem Computer ausführen. Schalte das nur für Projekte ein, denen du vertraust. Es gilt bis zum Beenden.',
      primary: 'Einschalten',
      close: 'Abbrechen',
    }));
  };

  const confirm = (heading: string, body: string, primary: string) => ask({ heading, body, primary, close: 'Abbrechen' });

  const askText = async (heading: string, label: string, placeholder: string) => {
    fileName.current = '';
    const ok = await ask({ heading, primary: 'OK', close: 'Abbrechen', body: 'text', label, placeholder });
    return ok ? fileName.current.trim() : '';
  };

  const newBranch = async () => {
    const name = await askText('Neuer Zweig', 'Name', 'mein-thema');
    if (name) await git.run('Zweig anlegen', () => api.gitBranch('create', name));
  };

  const cloneRepository = async () => {
    const url = await askText('Repository klonen', 'Adresse', 'https://github.com/name/projekt.git');
    if (!url) return;
    setStatus('Klone …');
    await switchProject(() => api.gitClone(url));
  };

  // Ereignisse von Tastatur, Menü und Fenster brauchen immer den aktuellen Stand.
  const actions = useRef({ compile, save, openDialog, exportPdf, showInPdf, switchProject, documents, project, git, showCommit });
  actions.current = { compile, save, openDialog, exportPdf, showInPdf, switchProject, documents, project, git, showCommit };

  useEffect(() => {
    api.systemInfo().then((info) => {
      setSystem(info);
      document.documentElement.classList.toggle('material', info.material);
      document.documentElement.dataset.os = info.platform;
      setAccent(stored('accent', 'system'), info);
    }).catch(report);
    setTheme(savedTheme());
    api.detectTex().then(setTex).catch(report);
    if (stored('update', 'on') === 'on') void checkUpdate(false);
    void actions.current.switchProject(api.openInitial);

    const command = (id: string) => {
      const a = actions.current;
      if (id === 'open-file') void a.openDialog(false);
      else if (id === 'open-folder') void a.openDialog(true);
      else if (id === 'save') void a.save();
      else if (id === 'compile') void a.compile();
      else if (id === 'export') void a.exportPdf();
      else if (id === 'sync') void a.showInPdf();
      else if (id === 'commit') a.showCommit();
      else if (id === 'pull') void a.git.run('Aktualisieren', () => api.gitSync('pull'));
      else if (id === 'push') void a.git.run('Push', () => api.gitSync('push'));
      else if (id === 'quit') void getCurrentWindow().close();
    };

    const keys = (event: KeyboardEvent) => {
      const mod = event.ctrlKey || event.metaKey;
      const key = event.key.toLowerCase();
      let id: string | null = null;
      if (event.key === 'F5') id = 'compile';
      else if (mod && event.key === 'Enter') id = 'compile';
      else if (mod && event.altKey && event.code === 'KeyJ') id = 'sync';
      else if (mod && !event.altKey && key === 's') id = 'save';
      else if (mod && !event.altKey && key === 'o') id = event.shiftKey ? 'open-folder' : 'open-file';
      else if (mod && !event.altKey && key === 'e') id = 'export';
      else if (mod && !event.altKey && key === 'k') id = event.shiftKey ? 'push' : 'commit';
      else if (mod && !event.altKey && key === 't') id = 'pull';
      else if (mod && key === 'p') { event.preventDefault(); return; }
      if (!id) return;
      event.preventDefault();
      event.stopPropagation();
      command(id);
    };
    window.addEventListener('keydown', keys, true);

    const focus = () => {
      const a = actions.current;
      if (!a.project) return;
      a.documents.refresh().catch(report);
      void a.git.refresh();
      api.listTree().then((tree) => setProject((old) => old && { ...old, tree })).catch(() => {});
    };
    const blur = () => { actions.current.documents.saveAll().catch(report); };
    window.addEventListener('focus', focus);
    window.addEventListener('blur', blur);

    const unlisten = [
      listen<string>('menu', (e) => command(e.payload)),
      listen<string>('tex-progress', (e) => setTexStep((old) => (old === null ? old : e.payload))),
      listen<string>('compile-progress', (e) => { if (compilingRef.current) setStatus(e.payload); }),
      listen('open-pending', () => void actions.current.switchProject(api.openInitial)),
      getCurrentWindow().onCloseRequested(async (event) => {
        try {
          await actions.current.documents.saveAll();
          await api.cancelCompile();
        } catch (e) {
          event.preventDefault();
          if (await ask({ heading: 'Speichern fehlgeschlagen', body: String(e), primary: 'Trotzdem beenden', close: 'Zurück' })) {
            await getCurrentWindow().destroy();
          }
        }
      }),
    ];
    return () => {
      window.removeEventListener('keydown', keys, true);
      window.removeEventListener('focus', focus);
      window.removeEventListener('blur', blur);
      unlisten.forEach((p) => void p.then((off) => off()));
    };
    // Einmalig beim Start; aktuelle Funktionen kommen über `actions`.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, []);

  useEffect(() => { if (active) void refreshStructure(); }, [active]); // eslint-disable-line react-hooks/exhaustive-deps

  useEffect(() => {
    getCurrentWindow().setTitle(project ? `${project.name} – GlimmerTeX` : 'GlimmerTeX').catch(() => {});
  }, [project]);

  const jump = (d: Diagnostic) => {
    if (d.file) void openFile(d.file, d.line ?? undefined);
  };

  const withView = (run: (v: NonNullable<typeof view.current>) => void) => () => { if (view.current) run(view.current); };
  const block = (template: string) => withView((v) => insertBlock(v, template));
  const around = (before: string, after: string) => withView((v) => wrap(v, before, after));
  const mod = system?.platform === 'macos' ? '⌘' : 'Strg+';
  const noEditor = !active;

  return (
    <div className="app">
      <TitleBar platform={system?.platform} tabs={tabs} active={active} canAdd={!!project}
        onShow={documents.show} onClose={(path) => documents.close(path).catch(report)} onAdd={() => void newFile()} />
      <div className="toolbar">
        <DropDownButton title="Öffnen oder neu anlegen">
          <Icon name="open" /> <span className="label">Öffnen</span>
          <MenuFlyout slot="flyout" label="Öffnen">
            <MenuFlyoutItem accelerator={`${mod}O`} onClick={() => openDialog(false)}>Datei öffnen …</MenuFlyoutItem>
            <MenuFlyoutItem accelerator={`${mod}⇧O`.replace('Strg+⇧', 'Strg+Umschalt+')} onClick={() => openDialog(true)}>Ordner öffnen …</MenuFlyoutItem>
            <MenuFlyoutItem onClick={() => void cloneRepository()}>Git-Repository klonen …</MenuFlyoutItem>
            <MenuFlyoutSeparator />
            <MenuFlyoutSubItem text="Neu aus Vorlage">
              {TEMPLATES.map(([id, label]) => <MenuFlyoutItem key={id} onClick={() => fromTemplate(id)}>{label}</MenuFlyoutItem>)}
            </MenuFlyoutSubItem>
          </MenuFlyout>
        </DropDownButton>
        <Button appearance="subtle" title={`Speichern (${mod}S)`} aria-label="Speichern" disabled={noEditor} onClick={save}><Icon name="save" /></Button>
        <span className="separator" />
        <Button appearance="subtle" title={`Fett (${mod}B)`} aria-label="Fett" disabled={noEditor} onClick={around('\\textbf{', '}')}><Icon name="bold" /></Button>
        <Button appearance="subtle" title={`Kursiv (${mod}I)`} aria-label="Kursiv" disabled={noEditor} onClick={around('\\textit{', '}')}><Icon name="italic" /></Button>
        <Button id="menu-heading" appearance="subtle" title="Überschrift" aria-label="Überschrift" disabled={noEditor}><Icon name="heading" /></Button>
        <MenuFlyout anchor="menu-heading" placement="bottom-start" label="Überschrift">
            <MenuFlyoutItem onClick={around('\\section{', '}')}>Abschnitt</MenuFlyoutItem>
            <MenuFlyoutItem onClick={around('\\subsection{', '}')}>Unterabschnitt</MenuFlyoutItem>
            <MenuFlyoutItem onClick={around('\\subsubsection{', '}')}>Unter-Unterabschnitt</MenuFlyoutItem>
          </MenuFlyout>
        <Button id="menu-list" appearance="subtle" title="Liste" aria-label="Liste" disabled={noEditor}><Icon name="list" /></Button>
        <MenuFlyout anchor="menu-list" placement="bottom-start" label="Liste">
            <MenuFlyoutItem onClick={block('\\begin{itemize}\n\t\\item #{}\n\\end{itemize}')}>Aufzählung</MenuFlyoutItem>
            <MenuFlyoutItem onClick={block('\\begin{enumerate}\n\t\\item #{}\n\\end{enumerate}')}>Nummerierte Liste</MenuFlyoutItem>
          </MenuFlyout>
        <Button id="menu-math" appearance="subtle" title="Mathematik" aria-label="Mathematik" disabled={noEditor}><Icon name="math" /></Button>
        <MenuFlyout anchor="menu-math" placement="bottom-start" label="Mathematik">
            <MenuFlyoutItem onClick={around('$', '$')}>Formel im Text</MenuFlyoutItem>
            <MenuFlyoutItem onClick={block('\\begin{equation}\n\t#{}\n\\end{equation}')}>Gleichung</MenuFlyoutItem>
            <MenuFlyoutItem onClick={block('\\frac{#{}}{#{}}')}>Bruch</MenuFlyoutItem>
            <MenuFlyoutItem onClick={block('\\sqrt{#{}}')}>Wurzel</MenuFlyoutItem>
          </MenuFlyout>
        <Button id="menu-insert" appearance="subtle" title="Einfügen" aria-label="Einfügen" disabled={noEditor}><Icon name="insert" /></Button>
        <MenuFlyout anchor="menu-insert" placement="bottom-start" label="Einfügen">
            <MenuFlyoutItem onClick={block('\\begin{figure}[ht]\n\t\\centering\n\t\\includegraphics[width=0.8\\linewidth]{#{datei}}\n\t\\caption{#{Beschreibung}}\n\t\\label{fig:#{name}}\n\\end{figure}')}>Abbildung</MenuFlyoutItem>
            <MenuFlyoutItem onClick={block('\\begin{table}[ht]\n\t\\centering\n\t\\begin{tabular}{ll}\n\t\t\\hline\n\t\t#{A} & #{B} \\\\\\\\\n\t\t\\hline\n\t\\end{tabular}\n\t\\caption{#{Beschreibung}}\n\t\\label{tab:#{name}}\n\\end{table}')}>Tabelle</MenuFlyoutItem>
            <MenuFlyoutSeparator />
            <MenuFlyoutItem onClick={around('\\cite{', '}')}>Zitat</MenuFlyoutItem>
            <MenuFlyoutItem onClick={around('\\ref{', '}')}>Verweis</MenuFlyoutItem>
            <MenuFlyoutItem onClick={around('\\label{', '}')}>Sprungmarke</MenuFlyoutItem>
            <MenuFlyoutItem onClick={around('\\footnote{', '}')}>Fußnote</MenuFlyoutItem>
          </MenuFlyout>
        <Button appearance="subtle" title="Suchen und Ersetzen" disabled={noEditor} onClick={documents.openSearch}><Icon name="search" /> <span className="label">Suchen</span></Button>
        <span className="spacer" />
        <BranchMenu git={git} mod={mod} onCommit={showCommit} onNewBranch={() => void newBranch()} onError={report} />
        {compiling && <ProgressRing className="ring" />}
        {compiling ? (
          <Button onClick={() => void api.cancelCompile()}><Icon name="stop" /> <span className="label">Abbrechen</span></Button>
        ) : (
          <Button appearance="accent" title={`Kompilieren (${mod}Enter)`} disabled={!project} onClick={() => void compile()}>
            <Icon name="play" /> <span className="label">Kompilieren</span>
          </Button>
        )}
        <DropDownButton title="TeX-Programm">
          {ENGINES.find(([id]) => id === engine)?.[1]}
          <MenuFlyout slot="flyout" label="TeX-Programm">
            {ENGINES.map(([id, label]) => (
              <MenuFlyoutItem key={id} type="radio" group="engine" checked={engine === id}
                onClick={() => { setEngine(id); store('engine', id); }}>{label}</MenuFlyoutItem>
            ))}
          </MenuFlyout>
        </DropDownButton>
        <Button appearance="subtle" title={`Stelle im PDF zeigen (${mod}Alt+J)`} aria-label="Im PDF zeigen" disabled={noEditor || !pdf.path || !tex?.synctex} onClick={showInPdf}><Icon name="sync" /></Button>
        <Button id="menu-settings" appearance="subtle" title="Einstellungen" aria-label="Einstellungen"><Icon name="settings" /></Button>
        <MenuFlyout anchor="menu-settings" placement="bottom-end" label="Einstellungen">
            <MenuFlyoutSubItem text="Darstellung">
              {([['system', 'Wie im System'], ['light', 'Hell'], ['dark', 'Dunkel']] as const).map(([id, label]) => (
                <MenuFlyoutItem key={id} type="radio" group="theme" checked={theme === id}
                  onClick={() => { setThemeState(id); setTheme(id); }}>{label}</MenuFlyoutItem>
              ))}
            </MenuFlyoutSubItem>
            <MenuFlyoutSubItem text="Akzentfarbe">
              {ACCENTS.map(([id, label]) => (
                <MenuFlyoutItem key={id} type="radio" group="accent" checked={accent === id}
                  onClick={() => { setAccentState(id); store('accent', id); setAccent(id, system); }}>{label}</MenuFlyoutItem>
              ))}
            </MenuFlyoutSubItem>
            <MenuFlyoutSeparator />
            <MenuFlyoutItem type="toggle" checked={auto} onClick={() => { setAuto(!auto); store('auto', auto ? 'off' : 'on'); }}>
              Nach dem Speichern kompilieren
            </MenuFlyoutItem>
            <MenuFlyoutItem type="toggle" checked={shellEscape} onClick={() => void toggleShellEscape()}>Shell Escape erlauben</MenuFlyoutItem>
            <MenuFlyoutSeparator />
            <MenuFlyoutItem type="toggle" checked={autoUpdate} onClick={() => { setAutoUpdate(!autoUpdate); store('update', autoUpdate ? 'off' : 'on'); }}>
              Beim Start nach Updates suchen
            </MenuFlyoutItem>
            <MenuFlyoutItem onClick={() => void checkUpdate(true)}>Jetzt nach Updates suchen</MenuFlyoutItem>
            <MenuFlyoutSeparator />
            <MenuFlyoutItem disabled>
              {tex?.distribution ?? 'Keine TeX-Distribution gefunden'}
            </MenuFlyoutItem>
          </MenuFlyout>
      </div>

      <div className="notices">
        {texStep !== null && (
          <InfoBar open heading="TeX wird installiert" message={texStep} closable={false}>
            <ProgressBar className="install-progress" indeterminate />
            <Button slot="action" onClick={() => void api.cancelInstall()}>Abbrechen</Button>
          </InfoBar>
        )}
        {texStep === null && tex && !tex.ready && (
          <InfoBar open severity="warning" heading="Zum Kompilieren fehlt noch TeX" closable={false}
            message={tex.installable
              ? 'GlimmerTeX kann es für dich einrichten: TinyTeX mit den nötigen Paketen, ein paar hundert Megabyte von GitHub und CTAN, ohne Administratorrechte.'
              : tex.problem ?? ''}>
            <span slot="action" className="row">
              {tex.installable && <Button appearance="accent" onClick={() => void installTex()}>TeX jetzt installieren</Button>}
              <Button onClick={() => api.detectTex().then(setTex).catch(report)}>Erneut suchen</Button>
            </span>
          </InfoBar>
        )}
        {texStep === null && tex?.managed && missing.length > 0 && (
          <InfoBar open severity="warning" heading="Es fehlen TeX-Pakete" message={missing.join(', ')} closable={false}>
            <Button slot="action" appearance="accent" onClick={() => void installTex(missing)}>Nachinstallieren</Button>
          </InfoBar>
        )}
        {update && (
          <InfoBar open heading={`GlimmerTeX ${update} ist da`} message="Deine Dateien werden vorher gespeichert; danach startet die App neu." onClosed={() => setUpdate(null)}>
            <Button slot="action" appearance="accent" disabled={installing} onClick={() => void installUpdate()}>
              {installing ? 'Wird installiert …' : 'Installieren'}
            </Button>
          </InfoBar>
        )}
        {error && <InfoBar key={error} open severity="error" heading="Fehler" message={error} onClosed={() => setError(null)} />}
      </div>

      <main className="workspace">
        <Sidebar name={project?.name ?? null} tree={project?.tree ?? []} active={active} main={structure.main}
          headings={structure.headings} onOpen={openFile} onNewFile={() => void newFile()}
          view={side} onView={(v) => (v === 'commit' ? showCommit() : setSide(v))} changes={git.status?.changes.length ?? 0}
          commit={<CommitPanel git={git} confirm={confirm} onDiff={(path) => void showDiff(path)} onOpen={(path) => void openFile(path)} />} />
        <GridSplitter aria-label="Breite der Seitenleiste" thumbVisible={false} />
        <section className="editor-pane">
          <div className="editor" ref={documents.attach} hidden={!active || !!diff} />
          {diff && <DiffView diff={diff} onClose={() => setDiff(null)}
            onOpen={() => { if (git.status?.root) void openFile(`${git.status.root}/${diff.path}`); }} />}
          {!active && !diff && (
            <div className="welcome">
              <h1>GlimmerTeX</h1>
              <p>Öffne ein Projekt oder beginne mit einer Vorlage.</p>
              <div className="row">
                <Button appearance="accent" onClick={() => openDialog(true)}>Ordner öffnen</Button>
                <Button onClick={() => openDialog(false)}>Datei öffnen</Button>
                <Button onClick={() => void cloneRepository()}>Git klonen</Button>
              </div>
              <div className="row">
                {TEMPLATES.map(([id, label]) => <Button key={id} appearance="subtle" onClick={() => fromTemplate(id)}>{label}</Button>)}
              </div>
            </div>
          )}
        </section>
        <GridSplitter aria-label="Breite der Vorschau" thumbVisible={false} />
        <PdfView path={pdf.path} version={pdf.version} highlight={highlight} canExport={!!pdf.path}
          onExport={() => void exportPdf()} onSource={showSource} onError={report} />
      </main>

      <Problems diagnostics={diagnostics} log={log} status={status} open={panel.open} view={panel.view}
        onToggle={(open) => setPanel((p) => ({ ...p, open }))} onView={(v) => { setPanel((p) => ({ ...p, view: v })); git.showLog(v === 'git'); }} onJump={jump}
        git={git.status?.root ? <GitLog commits={git.commits} onDiff={(path, commit) => void showDiff(path, commit)} onError={report} /> : undefined}>
        {active && !diff && (
          <>
            <span>Zeile {documents.cursor.line}, Spalte {documents.cursor.column}</span>
            <span>{tabs.find((t) => t.path === active)?.crlf ? 'Windows (CRLF)' : 'Unix (LF)'}</span>
            <span>{tabs.find((t) => t.path === active)?.bom ? 'UTF-8 mit BOM' : 'UTF-8'}</span>
          </>
        )}
      </Problems>

      <ContentDialog ref={dialog} heading={question?.heading ?? ''} primaryButtonText={question?.primary ?? ''}
        secondaryButtonText={question?.secondary ?? ''}
        closeButtonText={question?.close ?? ''} defaultButton={question?.body === 'text' ? 'primary' : 'close'}>
        {question?.body === 'text'
          ? <TextBox key={dialogKey} header={question.label} placeholder={question.placeholder} onInput={(e) => { fileName.current = e.currentTarget.value; }} />
          : question?.body}
      </ContentDialog>
    </div>
  );
}
