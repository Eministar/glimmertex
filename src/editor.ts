// CodeMirror: Sprache, Farben, Vervollständigung und LaTeX-Befehle.
import { autocompletion, closeBrackets, closeBracketsKeymap, completionKeymap, snippet, snippetCompletion,
  type Completion, type CompletionContext, type CompletionResult } from '@codemirror/autocomplete';
import { defaultKeymap, history, historyKeymap, indentWithTab } from '@codemirror/commands';
import { bracketMatching, HighlightStyle, indentOnInput, StreamLanguage, syntaxHighlighting } from '@codemirror/language';
import { stex } from '@codemirror/legacy-modes/mode/stex';
import { highlightSelectionMatches, search, searchKeymap } from '@codemirror/search';
import { EditorState, type Extension } from '@codemirror/state';
import { drawSelection, EditorView, highlightActiveLine, highlightActiveLineGutter, keymap, lineNumbers } from '@codemirror/view';
import { tags } from '@lezer/highlight';
import type { Symbols } from './api';

const highlight = HighlightStyle.define([
  { tag: tags.tagName, color: 'var(--syn-command)' },
  { tag: [tags.keyword, tags.standard(tags.name)], color: 'var(--syn-command)' },
  { tag: [tags.atom, tags.labelName], color: 'var(--syn-argument)' },
  { tag: [tags.number, tags.variableName], color: 'var(--syn-math)' },
  { tag: tags.comment, color: 'var(--syn-comment)', fontStyle: 'italic' },
  { tag: tags.bracket, color: 'var(--syn-bracket)' },
  { tag: tags.invalid, color: 'var(--syn-error)' },
]);

/** Befehle mit Feldern, zwischen denen Tab springt. */
const COMMANDS: Completion[] = [
  ...[
    'part{#{}}', 'chapter{#{}}', 'section{#{}}', 'subsection{#{}}', 'subsubsection{#{}}', 'paragraph{#{}}',
    'textbf{#{}}', 'textit{#{}}', 'emph{#{}}', 'underline{#{}}', 'texttt{#{}}', 'footnote{#{}}',
    'label{#{}}', 'ref{#{}}', 'eqref{#{}}', 'pageref{#{}}', 'cite{#{}}', 'parencite{#{}}', 'textcite{#{}}',
    'input{#{}}', 'include{#{}}', 'usepackage{#{}}', 'includegraphics[width=#{0.8}\\linewidth]{#{}}',
    'caption{#{}}', 'frac{#{}}{#{}}', 'sqrt{#{}}', 'sum_{#{}}^{#{}}', 'int_{#{}}^{#{}}', 'lim_{#{}}',
    'href{#{url}}{#{Text}}', 'url{#{}}', 'enquote{#{}}', 'newcommand{\\#{name}}{#{}}',
    'item ', 'centering', 'newpage', 'clearpage', 'noindent', 'tableofcontents', 'maketitle',
    'printbibliography', 'hline', 'toprule', 'midrule', 'bottomrule', 'alpha', 'beta', 'gamma', 'delta',
    'epsilon', 'lambda', 'mu', 'pi', 'rho', 'sigma', 'phi', 'omega', 'Delta', 'Sigma', 'Omega', 'cdot',
    'times', 'pm', 'approx', 'neq', 'leq', 'geq', 'infty', 'partial', 'nabla', 'rightarrow', 'Rightarrow',
  ].map((body) =>
    snippetCompletion('\\' + body, { label: '\\' + body.match(/^[a-zA-Z]+/)![0], type: 'function' })),
];

const ENVIRONMENTS = ['abstract', 'align', 'align*', 'center', 'description', 'document', 'enumerate',
  'equation', 'equation*', 'figure', 'itemize', 'matrix', 'pmatrix', 'quote', 'table', 'tabular', 'verbatim'];

function latexCompletions(symbols: () => Symbols) {
  return (context: CompletionContext): CompletionResult | null => {
    const argument = context.matchBefore(/\\[a-zA-Z]*(cite|ref)[a-zA-Z]*\*?(\[[^\]]*\])*\{[^}]*$/);
    if (argument) {
      const from = Math.max(argument.text.lastIndexOf('{'), argument.text.lastIndexOf(',')) + 1;
      const cite = /cite/.test(argument.text);
      const list = cite ? symbols().citations : symbols().labels;
      return {
        from: argument.from + from,
        options: list.map((label) => ({ label, type: 'constant' })),
        validFor: /^[^,}]*$/,
      };
    }
    const env = context.matchBefore(/\\begin\{[a-zA-Z*]*$/);
    if (env) {
      return {
        from: env.from + '\\begin{'.length,
        options: ENVIRONMENTS.map((name) => ({
          label: name,
          type: 'type',
          apply: (view: EditorView, completion: Completion, from: number, to: number) => {
            // Die automatisch ergänzte Klammer mit ersetzen.
            const end = view.state.sliceDoc(to, to + 1) === '}' ? to + 1 : to;
            const item = name === 'itemize' || name === 'enumerate' || name === 'description' ? '\\item ' : '';
            snippet(`${name}}\n\t${item}#{}\n\\end{${name}}`)(view, completion, from, end);
          },
        })),
        validFor: /^[a-zA-Z*]*$/,
      };
    }
    const command = context.matchBefore(/\\[a-zA-Z]*$/);
    if (!command || (command.to - command.from < 2 && !context.explicit)) return null;
    return { from: command.from, options: COMMANDS, validFor: /^\\[a-zA-Z]*$/ };
  };
}

/** Umschließt die Auswahl bzw. setzt den Cursor zwischen die beiden Teile. */
export function wrap(view: EditorView, before: string, after: string): boolean {
  const { from, to } = view.state.selection.main;
  view.dispatch({
    changes: [{ from, insert: before }, { from: to, insert: after }],
    selection: { anchor: from + before.length, head: to + before.length },
    scrollIntoView: true,
    userEvent: 'input',
  });
  view.focus();
  return true;
}

/** Fügt einen Block in eigenen Zeilen ein. */
export function insertBlock(view: EditorView, template: string) {
  const { from, to } = view.state.selection.main;
  const line = view.state.doc.lineAt(from);
  const prefix = view.state.sliceDoc(line.from, from).trim() ? '\n' : '';
  snippet(prefix + template)(view, null, from, to);
  view.focus();
}

export function goToLine(view: EditorView, lineNumber: number, focus = true) {
  const line = view.state.doc.line(Math.min(Math.max(lineNumber, 1), view.state.doc.lines));
  view.dispatch({ selection: { anchor: line.from }, effects: EditorView.scrollIntoView(line.from, { y: 'center' }) });
  if (focus) view.focus();
}

const GERMAN = {
  'Find': 'Suchen', 'Replace': 'Ersetzen', 'next': 'Weiter', 'previous': 'Zurück', 'all': 'Alle',
  'match case': 'Groß/Klein', 'regexp': 'RegEx', 'by word': 'Ganze Wörter', 'replace': 'Ersetzen',
  'replace all': 'Alle ersetzen', 'close': 'Schließen', 'Go to line': 'Gehe zu Zeile', 'go': 'Los',
  'current match': 'Aktueller Treffer', 'on line': 'in Zeile',
  'replaced match on line $': 'Treffer in Zeile $ ersetzt', 'replaced $ matches': '$ Treffer ersetzt',
};

export function createState(doc: string, symbols: () => Symbols, onChange: () => void,
  onCursor: (line: number, column: number) => void): EditorState {
  const extensions: Extension[] = [
    lineNumbers(),
    highlightActiveLineGutter(),
    highlightActiveLine(),
    history(),
    drawSelection(),
    EditorState.allowMultipleSelections.of(true),
    indentOnInput(),
    bracketMatching(),
    closeBrackets(),
    highlightSelectionMatches(),
    search({ top: true }),
    EditorState.phrases.of(GERMAN),
    StreamLanguage.define(stex),
    syntaxHighlighting(highlight),
    autocompletion({ override: [latexCompletions(symbols)] }),
    EditorView.lineWrapping,
    EditorView.contentAttributes.of({ spellcheck: 'false', autocorrect: 'off', autocapitalize: 'off' }),
    keymap.of([
      { key: 'Mod-b', run: (v) => wrap(v, '\\textbf{', '}') },
      { key: 'Mod-i', run: (v) => wrap(v, '\\textit{', '}') },
      ...closeBracketsKeymap,
      ...completionKeymap,
      ...searchKeymap,
      ...historyKeymap,
      ...defaultKeymap,
      indentWithTab,
    ]),
    EditorView.updateListener.of((update) => {
      if (update.docChanged) onChange();
      if (update.docChanged || update.selectionSet) {
        const head = update.state.selection.main.head;
        const line = update.state.doc.lineAt(head);
        onCursor(line.number, head - line.from + 1);
      }
    }),
  ];
  return EditorState.create({ doc, extensions });
}
