// Erzeugt latest.json für den Auto-Updater aus den signierten Dateien eines Releases.
// Aufruf: node scripts/latest-json.mjs <Ordner> <Tag, z. B. v0.2.0>
import { existsSync, readdirSync, readFileSync, writeFileSync } from 'node:fs';
import { join } from 'node:path';

const [dir, tag] = process.argv.slice(2);
if (!dir || !tag) throw new Error('Aufruf: latest-json.mjs <Ordner> <Tag>');

const platforms = {};
for (const file of readdirSync(dir)) {
  if (!file.endsWith('.sig')) continue;
  const asset = file.slice(0, -4);
  if (!existsSync(join(dir, asset))) throw new Error(`${asset} fehlt`);
  const entry = {
    signature: readFileSync(join(dir, file), 'utf8').trim(),
    url: `https://github.com/Eministar/glimmertex/releases/download/${tag}/${encodeURIComponent(asset)}`,
  };
  if (asset.endsWith('.exe')) platforms['windows-x86_64'] = entry;
  // Die Universal-App dient beiden Mac-Prozessoren.
  if (asset.endsWith('.app.tar.gz')) platforms['darwin-aarch64'] = platforms['darwin-x86_64'] = entry;
}
if (Object.keys(platforms).length === 0) {
  console.log('Keine signierten Dateien: latest.json wird nicht erzeugt.');
} else {
  writeFileSync(join(dir, 'latest.json'), JSON.stringify(
    { version: tag.replace(/^v/, ''), pub_date: new Date().toISOString(), platforms }, null, 2));
  console.log(`latest.json: ${Object.keys(platforms).join(', ')}`);
}
