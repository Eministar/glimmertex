// Fluent System Icons von Microsoft: dieselbe Familie wie in Windows 11, auch unter macOS verfügbar.
import add from '@fluentui/svg-icons/icons/add_16_regular.svg?raw';
import branch from '@fluentui/svg-icons/icons/branch_16_regular.svg?raw';
import refresh from '@fluentui/svg-icons/icons/arrow_clockwise_16_regular.svg?raw';
import undo from '@fluentui/svg-icons/icons/arrow_undo_16_regular.svg?raw';
import bold from '@fluentui/svg-icons/icons/text_bold_16_regular.svg?raw';
import close from '@fluentui/svg-icons/icons/dismiss_16_regular.svg?raw';
import document from '@fluentui/svg-icons/icons/document_16_regular.svg?raw';
import exportPdf from '@fluentui/svg-icons/icons/arrow_export_16_regular.svg?raw';
import fit from '@fluentui/svg-icons/icons/arrow_fit_16_regular.svg?raw';
import heading from '@fluentui/svg-icons/icons/text_header_1_20_regular.svg?raw';
import insert from '@fluentui/svg-icons/icons/table_16_regular.svg?raw';
import italic from '@fluentui/svg-icons/icons/text_italic_16_regular.svg?raw';
import list from '@fluentui/svg-icons/icons/text_bullet_list_16_regular.svg?raw';
import math from '@fluentui/svg-icons/icons/math_formula_16_regular.svg?raw';
import minus from '@fluentui/svg-icons/icons/subtract_16_regular.svg?raw';
import open from '@fluentui/svg-icons/icons/folder_open_16_regular.svg?raw';
import play from '@fluentui/svg-icons/icons/play_16_regular.svg?raw';
import save from '@fluentui/svg-icons/icons/save_16_regular.svg?raw';
import search from '@fluentui/svg-icons/icons/search_16_regular.svg?raw';
import settings from '@fluentui/svg-icons/icons/settings_16_regular.svg?raw';
import stop from '@fluentui/svg-icons/icons/stop_16_regular.svg?raw';
import sync from '@fluentui/svg-icons/icons/arrow_sync_circle_16_regular.svg?raw';

const ICONS = {
  bold, branch, refresh, undo, close, document, export: exportPdf, fit, heading, insert, italic, list, math, minus, open, play,
  plus: add, save, search, settings, stop, sync,
};

export function Icon({ name, size = 16 }: { name: keyof typeof ICONS; size?: number }) {
  return (
    <span className="icon" aria-hidden="true" style={{ width: size, height: size }}
      dangerouslySetInnerHTML={{ __html: ICONS[name] }} />
  );
}
