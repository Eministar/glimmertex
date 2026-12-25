// Ende-zu-Ende-Test der echten App über WebDriver (Linux): Öffnen, Kompilieren, Fehleranzeige.
// Voraussetzungen: tauri-driver, WebKitWebDriver, TeX und `tauri build --debug --no-bundle`.
// Aufruf: xvfb-run -a node scripts/e2e.mjs [Ordner für Screenshots]
import { spawn } from 'node:child_process';
import assert from 'node:assert/strict';
import { copyFileSync, mkdirSync, mkdtempSync, readFileSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join, resolve } from 'node:path';

const shots = process.argv[2] ?? join(tmpdir(), 'glimmertex-shots');
mkdirSync(shots, { recursive: true });

// Testprojekt aus der Seminararbeit-Vorlage, mit eingebundenem Kapitel.
const project = mkdtempSync(join(tmpdir(), 'glimmertex-e2e-'));
mkdirSync(join(project, 'kapitel'));
const template = 'src-tauri/templates/seminararbeit';
copyFileSync(join(template, 'literatur.bib'), join(project, 'literatur.bib'));
const main = join(project, 'main.tex');
writeFileSync(main, readFileSync(join(template, 'main.tex'), 'utf8')
  .replace('\\subsection{Grundlagen}', '\\input{kapitel/grundlagen}'));
const chapter = join(project, 'kapitel', 'grundlagen.tex');
writeFileSync(chapter, '\\subsection{Grundlagen}\nDie Energie ist\n\\begin{equation}\n  E = mc^2 .\n\\end{equation}\n');

const driver = spawn('tauri-driver', [], { stdio: 'ignore' });
const base = 'http://127.0.0.1:4444';
const sleep = (ms) => new Promise((r) => setTimeout(r, ms));

async function call(method, path, body) {
  const response = await fetch(base + path, {
    method, headers: { 'content-type': 'application/json' }, body: body && JSON.stringify(body),
  });
  const json = await response.json();
  if (!response.ok) throw new Error(JSON.stringify(json.value));
  return json.value;
}

let session;
try {
  await sleep(1000);
  const created = await call('POST', '/session', {
    capabilities: { alwaysMatch: { 'tauri:options': {
      application: resolve('src-tauri/target/debug/glimmertex'), args: [main],
    } } },
  });
  session = `/session/${created.sessionId}`;
  const run = (script, ...args) => call('POST', `${session}/execute/sync`, { script, args });
  const until = async (script, label, timeout = 30000) => {
    const end = Date.now() + timeout;
    while (Date.now() < end) {
      const value = await run(script);
      if (value) return value;
      await sleep(200);
    }
    throw new Error(`Zeitüberschreitung: ${label}`);
  };
  const screenshot = async (name) =>
    writeFileSync(join(shots, `${name}.png`), Buffer.from(await call('GET', `${session}/screenshot`), 'base64'));
  const text = (selector) => `return document.querySelector('${selector}')?.textContent ?? ''`;
  const clickButton = (label) => run(
    `[...document.querySelectorAll('.toolbar win-button')].find((b) => b.textContent.includes(arguments[0])).click()`, label);
  const compileAndWait = async () => {
    await run(`document.querySelector('.status').textContent = ''`);
    await clickButton('Kompilieren');
    return until(`const s = document.querySelector('.status').textContent; return /Fertig|Fehlgeschlagen/.test(s) ? s : ''`,
      'Kompilieren', 60000);
  };

  // 1. Öffnen
  await until(`return document.querySelector('.tab')?.textContent.includes('main.tex')`, 'Tab main.tex');
  await until(`return document.querySelectorAll('.outline button').length >= 3`, 'Gliederung');
  assert.match(await run(text('.files')), /kapitel.*literatur\.bib.*main\.tex/s);
  assert.match(await run(text('.outline')), /Einleitung.*Grundlagen.*Fazit/s);
  await screenshot('1-geoeffnet');
  console.log('ok  Öffnen: Tab, Dateibaum, Gliederung');

  // 2. Kompilieren und Vorschau
  assert.match(await compileAndWait(), /Fertig: main\.tex · pdflatex/);
  await until(`return !!document.querySelector('.pdf-canvas canvas')`, 'PDF-Vorschau');
  await sleep(600);
  await screenshot('2-kompiliert');
  console.log('ok  Kompilieren mit Biber, PDF-Vorschau');

  // 3. Fehler: Kapitel über die Gliederung öffnen, tippen, automatisch speichern
  await run(`[...document.querySelectorAll('.outline button')].find((b) => b.textContent === 'Grundlagen').click()`);
  await until(`return document.querySelector('.cm-activeLine')?.textContent.includes('Grundlagen')`, 'Kapitel');
  const element = await call('POST', `${session}/element`, { using: 'css selector', value: '.cm-content' });
  const id = Object.values(element)[0];
  await call('POST', `${session}/element/${id}/value`, { text: '\uE010\uE007Hier \\gibtsnicht' }); // Ende, Eingabetaste
  await sleep(1500);
  assert.match(readFileSync(chapter, 'utf8'), /\\gibtsnicht/);
  console.log('ok  Automatisches Speichern');

  assert.match(await compileAndWait(), /Fehlgeschlagen/);
  await until(`return document.querySelector('.problem-list')?.textContent.includes('Unbekannter Befehl')`, 'Fehlerliste');
  assert.match(await run(text('.problem-list')), /gibtsnicht.*grundlagen\.tex:2/);
  await run(`[...document.querySelectorAll('.tab')].find((t) => t.textContent === 'main.tex').dispatchEvent(new MouseEvent('mousedown', { bubbles: true, button: 0 }))`);
  await sleep(200);
  await run(`document.querySelector('.problem-list button').click()`);
  await until(`return document.querySelector('.tab[aria-selected="true"]').textContent.includes('grundlagen.tex')
    && document.querySelector('.cm-activeLine')?.textContent.includes('gibtsnicht')`, 'Sprung zur Zeile');
  await screenshot('3-fehler');
  console.log('ok  Fehleranzeige: Datei, Zeile, Sprung in den Code');

  // 4. SyncTeX in beide Richtungen
  writeFileSync(chapter, '\\subsection{Grundlagen}\nDie Energie ist hoch.\n');
  await run(`window.dispatchEvent(new Event('focus'))`);
  await until(`return !document.querySelector('.cm-content').textContent.includes('gibtsnicht')`, 'externe Änderung neu geladen');
  assert.match(await compileAndWait(), /Fertig/);
  await run(`document.querySelector('.problems-head button[aria-pressed="true"]')?.click()`);
  await sleep(800);
  await run(`document.querySelectorAll('.cm-line')[1].scrollIntoView()`);
  const lines = await call('POST', `${session}/elements`, { using: 'css selector', value: '.cm-line' });
  await call('POST', `${session}/element/${Object.values(lines[1])[0]}/click`, {});
  await run(`document.querySelector('[aria-label="Im PDF zeigen"]').click()`);
  await until(`return !!document.querySelector('.sync-mark')`, 'SyncTeX zum PDF');
  await screenshot('4-synctex');
  await run(`const mark = document.querySelector('.sync-mark'); const page = mark.closest('.pdf-page'); const r = mark.getBoundingClientRect();
    [...document.querySelectorAll('.tab')].find((t) => t.textContent === 'main.tex').dispatchEvent(new MouseEvent('mousedown', { bubbles: true, button: 0 }));
    page.dispatchEvent(new MouseEvent('dblclick', { bubbles: true, clientX: r.left + 30, clientY: r.top + r.height / 2 }))`);
  await until(`return document.querySelector('.tab[aria-selected="true"]').textContent.includes('grundlagen.tex')`, 'SyncTeX zurück');
  console.log('ok  Externe Änderungen, SyncTeX in beide Richtungen');

  // 5. Vervollständigung, Suchen, Menüs, neue Datei
  const content = Object.values(await call('POST', `${session}/element`, { using: 'css selector', value: '.cm-content' }))[0];
  const type = (keys) => call('POST', `${session}/element/${content}/value`, { text: keys });
  await type('\uE010\uE007\\subsec');
  await until(`return document.querySelector('.cm-tooltip-autocomplete')?.textContent.includes('subsection')`, 'Vervollständigung');
  await sleep(200);
  await type('\uE007');
  await until(`return document.querySelector('.cm-content').textContent.includes('\\\\subsection{}')`, 'Befehl eingesetzt');
  await run(`[...document.querySelectorAll('.toolbar win-button')].find((b) => b.textContent.includes('Suchen')).click()`);
  await until(`return document.querySelector('.cm-search')?.textContent.includes('Alle ersetzen')`, 'Suchen und Ersetzen');
  await run(`document.querySelector('.cm-search button[name="close"]').click()`);
  const press = async (selector) => call('POST',
    `${session}/element/${Object.values(await call('POST', `${session}/element`, { using: 'css selector', value: selector }))[0]}/click`, {});
  await press('#menu-math');
  await sleep(400);
  await screenshot('5-menue');
  await run(`[...document.querySelectorAll('win-menu-flyout-item')].find((i) => i.textContent === 'Gleichung').click()`);
  await until(`return document.querySelector('.cm-content').textContent.includes('\\\\begin{equation}')`, 'Menüeintrag');
  await press('.sidebar .icon-button[title="Neue Datei"]');
  await sleep(500);
  await screenshot('6-dialog');
  const box = Object.values(await call('POST', `${session}/element`, { using: 'css selector', value: 'win-content-dialog win-text-box' }))[0];
  await call('POST', `${session}/element/${box}/value`, { text: 'anhang\uE007' });
  await until(`return document.querySelector('.tab[aria-selected="true"]').textContent.includes('anhang.tex')`, 'neue Datei');
  console.log('ok  Vervollständigung, Suchen, Menü, neue Datei');

  // 6. Dunkle Darstellung
  await run(`document.documentElement.dataset.winTheme = 'dark'`);
  await sleep(500);
  await screenshot('7-dunkel');
  // 7. Schließen speichert noch nicht gesicherte Änderungen (ohne auf das Autosave zu warten)
  const anhang = join(project, 'anhang.tex');
  const last = Object.values(await call('POST', `${session}/element`, { using: 'css selector', value: '.cm-content' }))[0];
  await call('POST', `${session}/element/${last}/value`, { text: 'Letzte Worte' });
  await run(`setTimeout(() => window.__TAURI_INTERNALS__.invoke('plugin:window|close', { label: 'main' }), 0)`);
  await sleep(1500);
  assert.equal(readFileSync(anhang, 'utf8'), 'Letzte Worte');
  session = undefined;
  console.log('ok  Speichern beim Schließen');

  console.log(`Alle Prüfungen bestanden. Screenshots: ${shots}`);
} finally {
  if (session) await call('DELETE', session).catch(() => {});
  driver.kill();
}
