// Regenerate the UI display names from the ISO code groups and Node's bundled CLDR data.
import { readFileSync, writeFileSync } from 'node:fs';

const codes = readFileSync(new URL('../assets/iso-639-2_utf-8.txt', import.meta.url), 'utf8');
const locales = ['de-de', 'es-419', 'es-es', 'fr-fr', 'it-it', 'nl', 'pl', 'pt-br'];
const names = locales.map(locale => new Intl.DisplayNames(locale, {
  type: 'language',
  fallback: 'none',
}));
const rows = [locales.join('\t')];

for (const line of codes.trim().split(/\r?\n/)) {
  const [bibliographic, terminology, short] = line.split('|');
  const tag = short || terminology || bibliographic;
  if (!/^[a-z]{2,3}$/.test(tag)) continue;

  const labels = names.map(display => display.of(tag) ?? '');
  if (labels.some(Boolean)) {
    const aliases = [bibliographic, terminology, short].filter(Boolean).join('|');
    rows.push([aliases, ...labels].join('\t').trimEnd());
  }
}

const catalog = new URL('../crates/ersatzrs-web/src/admin/languages/media/names.tsv', import.meta.url);
writeFileSync(catalog, rows.join('\n') + '\n');
