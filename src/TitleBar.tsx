// Titelzeile wie im Windows-11-Editor: die Tabs liegen in der Titelzeile.
// macOS behält die nativen Ampel-Knöpfe, Windows bekommt die Fensterknöpfe hier.
import { getCurrentWindow } from '@tauri-apps/api/window';
import { useEffect, useState } from 'react';
import { basename } from './api';
import { Icon } from './icons';
import type { Tab } from './useDocuments';

interface Props {
  platform: string | undefined;
  tabs: Tab[];
  active: string | null;
  canAdd: boolean;
  onShow: (path: string) => void;
  onClose: (path: string) => void;
  onAdd: () => void;
}

/** Die Zeichen der Windows-Fensterknöpfe aus der Schrift „Segoe Fluent Icons“. */
function CaptionButtons() {
  const [maximized, setMaximized] = useState(false);
  const window_ = getCurrentWindow();
  useEffect(() => {
    const update = () => window_.isMaximized().then(setMaximized).catch(() => {});
    void update();
    const off = window_.onResized(update);
    return () => void off.then((f) => f());
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, []);
  return (
    <div className="caption">
      <button aria-label="Minimieren" title="Minimieren" onClick={() => void window_.minimize()}>{'\uE921'}</button>
      <button aria-label={maximized ? 'Verkleinern' : 'Maximieren'} title={maximized ? 'Verkleinern' : 'Maximieren'}
        onClick={() => void window_.toggleMaximize()}>{maximized ? '\uE923' : '\uE922'}</button>
      <button className="close" aria-label="Schließen" title="Schließen" onClick={() => void window_.close()}>{'\uE8BB'}</button>
    </div>
  );
}

export function TitleBar({ platform, tabs, active, canAdd, onShow, onClose, onAdd }: Props) {
  return (
    <header className="titlebar" data-tauri-drag-region>
      <div className="tabs" role="tablist" data-tauri-drag-region>
        {tabs.map((tab) => (
          <div key={tab.path} className="tab" role="tab" aria-selected={tab.path === active} title={tab.path} tabIndex={0}
            onKeyDown={(e) => { if (e.target === e.currentTarget && (e.key === 'Enter' || e.key === ' ')) onShow(tab.path); }}
            onMouseDown={(e) => { if (e.button === 0) onShow(tab.path); }}
            onAuxClick={(e) => { if (e.button === 1) onClose(tab.path); }}>
            <Icon name="document" />
            <span className="tab-name">{basename(tab.path)}</span>
            {tab.dirty && <span className="dot" title="Wird gespeichert" />}
            <button className="icon-button" aria-label={`${basename(tab.path)} schließen`}
              onMouseDown={(e) => e.stopPropagation()} onClick={() => onClose(tab.path)}>
              <Icon name="close" size={12} />
            </button>
          </div>
        ))}
        {tabs.length === 0 && <span className="app-name" data-tauri-drag-region>GlimmerTeX</span>}
        <button className="icon-button new-tab" title="Neue Datei" aria-label="Neue Datei" onClick={onAdd} disabled={!canAdd}>
          <Icon name="plus" />
        </button>
      </div>
      <span className="drag" data-tauri-drag-region />
      {platform === 'windows' && <CaptionButtons />}
    </header>
  );
}
