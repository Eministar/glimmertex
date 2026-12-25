// Zeichnet die Bilder für die Installer aus dem App-Icon. Aufruf: node scripts/installer-art.mjs
// Braucht Playwright und ImageMagick (`convert`), weil NSIS alte BMP-Dateien verlangt.
import { execFileSync } from 'node:child_process';
import { readFileSync, rmSync } from 'node:fs';
import { createRequire } from 'node:module';

const { chromium } = createRequire(import.meta.url)('playwright');
const icon = `data:image/svg+xml;base64,${readFileSync('scripts/icon.svg').toString('base64')}`;
const page_ = (body, style) => `<style>*{margin:0;box-sizing:border-box}body{font-family:'Segoe UI',Inter,'Helvetica Neue',Arial,sans-serif;overflow:hidden;${style}}img{display:block}</style>${body}`;

const art = [
  // Windows: Seitenbild (Start- und Endseite) und Kopfbild.
  ['sidebar', 164, 314, page_(
    `<img src="${icon}" width="96" height="96" style="margin:40px auto 14px"><h1 style="font-size:20px;font-weight:600;text-align:center">GlimmerTeX</h1><p style="font-size:11px;text-align:center;opacity:.7;margin-top:6px">LaTeX, schnell und lokal</p>`,
    'background:#1f2a44;color:#fff')],
  ['header', 150, 57, page_(`<img src="${icon}" width="41" height="41" style="margin:8px 10px 0 auto">`, 'background:#fff')],
  // macOS: Hintergrund des .dmg-Fensters mit Pfeil zwischen App und Programme-Ordner.
  ['dmg-background', 660, 400, page_(
    `<h1 style="position:absolute;top:44px;width:100%;text-align:center;font-size:22px;font-weight:600">GlimmerTeX installieren</h1>
     <svg style="position:absolute;left:270px;top:170px" width="120" height="40" fill="none" stroke="#8a93a6" stroke-width="3" stroke-linecap="round" stroke-linejoin="round"><path d="M8 20h100m-16-14 16 14-16 14"/></svg>
     <p style="position:absolute;top:310px;width:100%;text-align:center;font-size:13px;color:#5b6375">Ziehe GlimmerTeX in den Programme-Ordner</p>`,
    'background:#f5f6f8;color:#1f2a44;width:660px;height:400px')],
];

const browser = await chromium.launch();
for (const [name, width, height, html] of art) {
  const page = await browser.newPage({ viewport: { width, height } });
  await page.setContent(html, { waitUntil: 'load' });
  const png = `src-tauri/installer/${name}.png`;
  await page.screenshot({ path: png });
  if (name !== 'dmg-background') {
    execFileSync('convert', [png, '-alpha', 'off', `BMP3:src-tauri/installer/${name}.bmp`]);
    rmSync(png);
  }
  await page.close();
}
await browser.close();
