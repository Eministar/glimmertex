// Typisierte Aufrufe der Rust-Befehle.
import { invoke } from '@tauri-apps/api/core';

export interface TreeNode { name: string; path: string; dir: boolean; children: TreeNode[] }
export interface ProjectInfo { root: string; name: string; tree: TreeNode[]; open_file: string | null }
export interface FileContent { content: string; mtime: number; crlf: boolean; bom: boolean }
export interface Heading { level: number; title: string; file: string; line: number }
export interface Symbols { labels: string[]; citations: string[] }
export interface Structure { main: string | null; pdf: string | null; headings: Heading[]; symbols: Symbols }
export interface TexInfo {
  ready: boolean; distribution: string | null; engines: string[];
  biber: boolean; synctex: boolean; problem: string | null; installable: boolean; managed: boolean;
}
export interface Diagnostic { severity: 'error' | 'warning' | 'box'; file: string | null; line: number | null; message: string }
export interface CompileResult {
  ok: boolean; cancelled: boolean; root_file: string; engine: string;
  pdf: string | null; diagnostics: Diagnostic[]; log: string;
}
export interface PdfPosition { page: number; x: number; y: number; width: number; height: number }
export interface SystemInfo { platform: string; accent: string | null; material: boolean }

export interface Change { path: string; old: string | null; kind: string }
export interface GitStatus {
  installed: boolean; root: string | null; branch: string | null; upstream: string | null;
  ahead: number; behind: number; merging: boolean; changes: Change[];
}
export interface GitBranches { local: string[]; remote: string[] }
export interface GitCommit {
  hash: string; author: string; date: string; subject: string; refs: string;
  graph: { column: number; lines: [number, number][] };
}

export const api = {
  gitStatus: () => invoke<GitStatus>('git_status'),
  gitDiff: (path: string, commit: string | null) => invoke<{ before: string; after: string }>('git_diff', { path, commit }),
  gitCommit: (paths: string[], message: string, amend: boolean) => invoke<void>('git_commit', { paths, message, amend }),
  gitRollback: (paths: string[]) => invoke<void>('git_rollback', { paths }),
  gitResolve: (path: string, side: 'ours' | 'theirs' | 'done') => invoke<void>('git_resolve', { path, side }),
  gitBranches: () => invoke<GitBranches>('git_branches'),
  gitBranch: (action: string, name: string) => invoke<void>('git_branch', { action, name }),
  gitSync: (action: 'fetch' | 'pull' | 'push' | 'init') => invoke<void>('git_sync', { action }),
  gitLog: () => invoke<GitCommit[]>('git_log'),
  gitCommitFiles: (commit: string) => invoke<string[]>('git_commit_files', { commit }),
  gitClone: (url: string) => invoke<ProjectInfo | null>('git_clone', { url }),
  gitSetup: () => invoke<string>('git_setup'),
  openDialog: (folder: boolean) => invoke<ProjectInfo | null>('open_dialog', { folder }),
  openInitial: () => invoke<ProjectInfo | null>('open_initial'),
  newFromTemplate: (template: string) => invoke<ProjectInfo | null>('new_from_template', { template }),
  listTree: () => invoke<TreeNode[]>('list_tree'),
  readFile: (path: string) => invoke<FileContent>('read_file', { path }),
  writeFile: (path: string, content: string, crlf: boolean, bom: boolean, expected: number | null) =>
    invoke<number>('write_file', { path, content, crlf, bom, expected }),
  createFile: (name: string) => invoke<string>('create_file', { name }),
  structure: (active: string | null) => invoke<Structure>('structure', { active }),
  detectTex: () => invoke<TexInfo>('detect_tex'),
  installTex: (files: string[]) => invoke<void>('install_tex', { files }),
  cancelInstall: () => invoke<void>('cancel_install'),
  compile: (active: string | null, engine: string, shellEscape: boolean) =>
    invoke<CompileResult>('compile', { active, engine, shellEscape }),
  cancelCompile: () => invoke<void>('cancel_compile'),
  readPdf: (path: string) => invoke<ArrayBuffer>('read_pdf', { path }),
  exportPdf: (pdf: string) => invoke<string | null>('export_pdf', { pdf }),
  syncForward: (source: string, line: number, column: number, pdf: string) =>
    invoke<PdfPosition>('synctex_forward', { source, line, column, pdf }),
  syncInverse: (pdf: string, page: number, x: number, y: number) =>
    invoke<{ file: string; line: number }>('synctex_inverse', { pdf, page, x, y }),
  systemInfo: () => invoke<SystemInfo>('system_info'),
  checkUpdate: () => invoke<{ version: string; current: string } | null>('check_update'),
  installUpdate: () => invoke<void>('install_update'),
  setWindowTheme: (theme: string) => invoke<void>('set_window_theme', { theme }),
};

export const basename = (path: string) => path.split(/[\\/]/).pop() ?? path;
