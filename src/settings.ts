// Darstellung: Hell/Dunkel und Akzentfarbe.
import { applyAccent } from '@winonweb/tokens/accent';
import { applyTheme, savedTheme, type Theme } from '@winonweb/tokens/theme';
import { api, type SystemInfo } from './api';

export type { Theme };
export { savedTheme };

export const ACCENTS = [
  ['system', 'Wie im System'], ['#0067c0', 'Blau'], ['#7160e8', 'Violett'], ['#c239b3', 'Pink'],
  ['#c42b1c', 'Rot'], ['#ca5010', 'Orange'], ['#0f7b0f', 'Grün'], ['#038387', 'Türkis'],
] as const;

export const stored = (key: string, fallback: string) => localStorage.getItem('glimmer.' + key) ?? fallback;
export const store = (key: string, value: string) => localStorage.setItem('glimmer.' + key, value);

export function setTheme(theme: Theme) {
  applyTheme(theme);
  api.setWindowTheme(theme).catch(console.error);
}

export function setAccent(choice: string, system: SystemInfo | null) {
  applyAccent(choice === 'system' ? system?.accent ?? '#0067c0' : choice);
}
