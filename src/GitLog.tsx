// Log mit Zweig-Graph wie in IntelliJ.
import { useState } from 'react';
import { api, basename, type GitCommit } from './api';

const COLORS = ['#3794ff', '#e8912d', '#b267e6', '#3fb950', '#f85149', '#39c5cf', '#d4a72c'];
const STEP = 12;
const HEIGHT = 24;
const x = (column: number) => 8 + column * STEP;

function Graph({ commit, above, width }: { commit: GitCommit; above?: GitCommit; width: number }) {
  const { column } = commit.graph;
  return (
    <svg width={width} height={HEIGHT} aria-hidden="true">
      {above?.graph.lines.map(([, to], i) => <line key={`a${i}`} x1={x(to)} y1={0} x2={x(to)} y2={HEIGHT / 2} stroke={COLORS[to % COLORS.length]} strokeWidth="1.5" />)}
      {commit.graph.lines.map(([from, to], i) => <path key={`b${i}`} d={`M${x(from)} ${HEIGHT / 2} C${x(from)} ${HEIGHT} ${x(to)} ${HEIGHT / 2} ${x(to)} ${HEIGHT}`} fill="none" stroke={COLORS[to % COLORS.length]} strokeWidth="1.5" />)}
      <circle cx={x(column)} cy={HEIGHT / 2} r="3.5" fill={COLORS[column % COLORS.length]} />
    </svg>
  );
}

export function GitLog({ commits, onDiff, onError }: { commits: GitCommit[]; onDiff: (path: string, commit: string) => void; onError: (e: unknown) => void }) {
  const [selected, setSelected] = useState<{ hash: string; files: string[] } | null>(null);
  const width = x(Math.max(0, ...commits.flatMap((c) => [c.graph.column, ...c.graph.lines.map(([, to]) => to)]))) + 8;
  const select = (hash: string) => api.gitCommitFiles(hash).then((files) => setSelected({ hash, files })).catch(onError);
  return (
    <div className="gitlog">
      <ul className="commits">
        {commits.length === 0 && <li className="empty">Noch keine Commits.</li>}
        {commits.map((c, i) => (
          <li key={c.hash}>
            <button aria-pressed={selected?.hash === c.hash} onClick={() => void select(c.hash)}>
              <Graph commit={c} above={commits[i - 1]} width={width} />
              <span className="subject">
                {c.refs.split(', ').filter(Boolean).map((r) => <span key={r} className="ref">{r.replace('HEAD -> ', '')}</span>)}
                {c.subject}
              </span>
              <span className="place">{c.author}</span>
              <span className="place">{c.date}</span>
            </button>
          </li>
        ))}
      </ul>
      {selected && (
        <ul className="commit-files">
          {selected.files.map((f) => (
            <li key={f}><button title={f} onClick={() => onDiff(f, selected.hash)}>{basename(f)} <span className="change-dir">{f.slice(0, -basename(f).length)}</span></button></li>
          ))}
        </ul>
      )}
    </div>
  );
}
