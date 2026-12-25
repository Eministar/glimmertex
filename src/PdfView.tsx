// PDF-Vorschau: Seiten werden erst gezeichnet, wenn sie in Sicht kommen.
import * as pdfjs from 'pdfjs-dist/legacy/build/pdf.mjs';
import workerUrl from 'pdfjs-dist/legacy/build/pdf.worker.min.mjs?url';
import type { PDFDocumentProxy } from 'pdfjs-dist';
import { useEffect, useRef, useState, type MouseEvent } from 'react';
import { api, type PdfPosition } from './api';
import { Icon } from './icons';

pdfjs.GlobalWorkerOptions.workerSrc = workerUrl;

interface Size { width: number; height: number }
export interface Highlight extends PdfPosition { key: number }

interface Props {
  path: string | null;
  /** Ändert sich nach jedem Kompilieren. */
  version: number;
  highlight: Highlight | null;
  canExport: boolean;
  onExport: () => void;
  onSource: (page: number, x: number, y: number) => void;
  onError: (message: string) => void;
}

function Page({ doc, number, size, scale }: { doc: PDFDocumentProxy; number: number; size: Size; scale: number }) {
  const holder = useRef<HTMLDivElement>(null);
  const [visible, setVisible] = useState(false);

  useEffect(() => {
    const observer = new IntersectionObserver(([entry]) => setVisible(entry.isIntersecting), {
      root: holder.current!.closest('.pdf-scroll'),
      rootMargin: '600px 0px',
    });
    observer.observe(holder.current!);
    return () => observer.disconnect();
  }, []);

  useEffect(() => {
    if (!visible) {
      // Speicher weit entfernter Seiten freigeben.
      holder.current!.replaceChildren();
      return;
    }
    let cancelled = false;
    let task: pdfjs.RenderTask | undefined;
    doc.getPage(number).then(async (page) => {
      if (cancelled) return;
      const viewport = page.getViewport({ scale: scale * window.devicePixelRatio });
      // Erst unsichtbar zeichnen, dann tauschen: kein Flackern beim Aktualisieren.
      const canvas = document.createElement('canvas');
      canvas.width = Math.ceil(viewport.width);
      canvas.height = Math.ceil(viewport.height);
      task = page.render({ canvas, viewport });
      await task.promise;
      if (!cancelled) holder.current?.replaceChildren(canvas);
    }).catch((error) => {
      if (!cancelled && error?.name !== 'RenderingCancelledException') console.error(error);
    });
    return () => { cancelled = true; task?.cancel(); };
  }, [doc, number, scale, visible]);

  return <div ref={holder} className="pdf-canvas" style={{ width: size.width * scale, height: size.height * scale }} />;
}

export function PdfView({ path, version, highlight, canExport, onExport, onSource, onError }: Props) {
  const scroll = useRef<HTMLDivElement>(null);
  const [loaded, setLoaded] = useState<{ doc: PDFDocumentProxy; sizes: Size[] } | null>(null);
  const [zoom, setZoom] = useState<number | 'fit'>('fit');
  const [width, setWidth] = useState(600);
  const [mark, setMark] = useState<Highlight | null>(null);
  const report = useRef(onError);
  report.current = onError;

  useEffect(() => {
    if (!path) { setLoaded(null); return; }
    let cancelled = false;
    (async () => {
      const data = await api.readPdf(path);
      const doc = await pdfjs.getDocument({ data: new Uint8Array(data), wasmUrl: '/pdfjs-wasm/' }).promise;
      const sizes: Size[] = [];
      for (let i = 1; i <= doc.numPages; i++) {
        const { width, height } = (await doc.getPage(i)).getViewport({ scale: 1 });
        sizes.push({ width, height });
      }
      if (cancelled) void doc.loadingTask.destroy();
      else setLoaded({ doc, sizes });
    })().catch((error) => { if (!cancelled) report.current(`PDF-Vorschau: ${error?.message ?? error}`); });
    return () => { cancelled = true; };
  }, [path, version]);

  // Altes Dokument erst freigeben, wenn das neue angezeigt wird.
  useEffect(() => () => { if (loaded) void loaded.doc.loadingTask.destroy(); }, [loaded]);

  useEffect(() => {
    const observer = new ResizeObserver(([entry]) => setWidth(entry.contentRect.width));
    observer.observe(scroll.current!);
    return () => observer.disconnect();
  }, []);

  const widest = loaded ? Math.max(...loaded.sizes.map((s) => s.width)) : 595;
  const scale = zoom === 'fit' ? Math.max(0.2, (width - 32) / widest) : zoom;
  const step = (factor: number) => setZoom(Math.min(5, Math.max(0.25, scale * factor)));

  useEffect(() => {
    const element = scroll.current!;
    const wheel = (event: WheelEvent) => {
      if (!event.ctrlKey && !event.metaKey) return;
      event.preventDefault();
      step(Math.exp(-event.deltaY / 300));
    };
    element.addEventListener('wheel', wheel, { passive: false });
    return () => element.removeEventListener('wheel', wheel);
  });

  useEffect(() => {
    if (!highlight) return;
    const page = scroll.current?.querySelectorAll<HTMLElement>('.pdf-page')[highlight.page - 1];
    if (!page) return;
    setMark(highlight);
    scroll.current!.scrollTo({ top: page.offsetTop + highlight.y * scale - scroll.current!.clientHeight / 3, behavior: 'smooth' });
    const timer = window.setTimeout(() => setMark(null), 1600);
    return () => window.clearTimeout(timer);
    // Nur bei einer neuen Sprungmarke scrollen, nicht beim Zoomen.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [highlight]);

  const source = (event: MouseEvent<HTMLDivElement>, page: number) => {
    const rect = event.currentTarget.getBoundingClientRect();
    onSource(page, (event.clientX - rect.left) / scale, (event.clientY - rect.top) / scale);
  };

  return (
    <section className="preview" aria-label="PDF-Vorschau">
      <header className="pane-head">
        <span className="pane-title">Vorschau{loaded ? ` · ${loaded.sizes.length} S.` : ''}</span>
        <button className="icon-button" title="Verkleinern" onClick={() => step(1 / 1.2)} disabled={!loaded}><Icon name="minus" /></button>
        <span className="zoom">{Math.round(scale * 75)} %</span>
        <button className="icon-button" title="Vergrößern" onClick={() => step(1.2)} disabled={!loaded}><Icon name="plus" /></button>
        <button className="icon-button" title="An Breite anpassen" aria-pressed={zoom === 'fit'} onClick={() => setZoom('fit')} disabled={!loaded}><Icon name="fit" /></button>
        <button className="icon-button" title="PDF exportieren" onClick={onExport} disabled={!canExport}><Icon name="export" /></button>
      </header>
      <div className="pdf-scroll" ref={scroll}>
        {!loaded && <p className="empty">Noch kein PDF. Kompiliere dein Dokument.</p>}
        {loaded?.sizes.map((size, index) => (
          <div key={index} className="pdf-page" title="Doppelklick: zur Quellstelle springen"
            onDoubleClick={(e) => source(e, index + 1)}
            onClick={(e) => { if (e.ctrlKey || e.metaKey) source(e, index + 1); }}>
            <Page doc={loaded.doc} number={index + 1} size={size} scale={scale} />
            {mark?.page === index + 1 && (
              <div key={mark.key} className="sync-mark" style={{
                top: mark.y * scale - 2, left: mark.x * scale - 2,
                width: Math.max(mark.width * scale, 40), height: mark.height * scale + 4,
              }} />
            )}
          </div>
        ))}
      </div>
    </section>
  );
}
