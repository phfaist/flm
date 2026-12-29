// The PDF view: the output's entry file at `/`, when it is a PDF file, drawn by pdf.js
// (`pdf-pages.ts`), which is loaded when the view first shows. A line above the pages gives
// Back and Forward, the page read, the number of pages and the zoom, with the buttons that
// step the zoom from where it is, however it was changed (the wheel and a pinch change it
// too, in `pdf-pages.ts`). The zoom keys and the status bar's label act on the same zoom
// (`zoom.tsx`); its reset is the zoom that fits the first page to the view's width. The zoom
// is the level of a PDF output that `zoom.tsx` keeps in the viewer settings: the view follows
// that level, and tells it each change the author makes. The links of the pages are followed
// in the view; Back and Forward go along the history of the places that the links left
// (`view-history.ts`), and so do their keys, the mouse's buttons and the program's commands
// while the view is shown. The view reads the file again at each change of the output
// served; the reading position, the zoom and the history stay, and the earlier file shows
// until the changed one is drawn.

import { useCallback, useEffect, useRef, useState } from 'preact/hooks';
import type { HistoryStep } from '../../shared/history';
import type { ZoomAction } from '../../shared/zoom';
import { Icon } from '../controls/icon';
import { entryBytes } from '../requests';
import { canGoBack, canGoForward } from '../state/history';
import { dispatch, preview } from '../state/store';
import { percent, steppedZoom } from '../state/zoom';
import { recordJump, stepViewHistory, useViewHistory, viewHistory } from '../view-history';
import { pdfZoom, setPdfZoom, useViewZoom } from '../zoom';
import type { Failure, Reading } from './pdf-pages';
import { PdfPages, loadPdfJs } from './pdf-pages';

/**
 * What failed, in the text of a failure: showing the file (loading pdf.js or the file,
 * drawing a page), or following a link.
 */
const FAILED: Record<Failure, string> = { show: 'show the PDF output', follow: 'follow the link' };

/** The text of a failure reported by pdf.js, or by the loading of its module. */
function failureText(error: unknown, failure: Failure): string {
  const detail = error instanceof Error ? error.message : String(error);
  return `Failed to ${FAILED[failure]}: ${detail}`;
}

function failed(error: unknown, failure: Failure): void {
  dispatch({ type: 'failed', text: failureText(error, failure) });
}

export function PdfView() {
  const revision = preview.value.revision;
  const scroller = useRef<HTMLDivElement>(null);
  const pages = useRef<PdfPages | null>(null);
  const [reading, setReading] = useState<Reading | null>(null);

  useEffect(() => {
    if (scroller.current === null) return undefined;
    const drawn = new PdfPages(scroller.current, setReading, failed, setPdfZoom, (from, to) => recordJump('pdf', from, to));
    pages.current = drawn;
    return () => {
      drawn.close();
      pages.current = null;
    };
  }, []);

  // Declared after the pages are made, so that the first file shows at the level.
  const level = pdfZoom.value;
  useEffect(() => pages.current?.follow(level), [level]);

  // Counts the reads started, so that the answer to an earlier read is dropped.
  const reads = useRef(0);
  useEffect(() => {
    const read = ++reads.current;
    void (async () => {
      const [library, data] = await Promise.all([loadPdfJs(), entryBytes('read the PDF output')]);
      if (data === null || read !== reads.current || pages.current === null) return;
      await pages.current.show(library, data);
    })().catch((error: unknown) => failed(error, 'show'));
  }, [revision]);

  const zoom = useCallback((action: ZoomAction) => pages.current?.command(action), []);
  useViewZoom(reading?.zoom ?? null, zoom);

  // A step of the history, once a file is shown.
  const step = useCallback((which: HistoryStep) => {
    const drawn = pages.current;
    if (drawn === null || drawn.place() === null) return;
    const to = stepViewHistory('pdf', which);
    if (to !== null) drawn.goTo(to);
  }, []);
  useViewHistory(step);
  const history = viewHistory('pdf');
  return (
    <main class="flm-output flm-pdf-output">
      <div class="flm-pdf-head">
        <span class="flm-pdf-history">
          <button type="button" aria-label="Back" title="Back" disabled={reading === null || !canGoBack(history)} onClick={() => step('back')}>
            <Icon name="chevron-left" size={14} />
          </button>
          <button type="button" aria-label="Forward" title="Forward" disabled={reading === null || !canGoForward(history)}
            onClick={() => step('forward')}>
            <Icon name="chevron-right" size={14} />
          </button>
        </span>
        <span>application/pdf</span>
        <span class="flm-pdf-spacer" />
        {reading !== null && (
          <>
            <span class="flm-pdf-pages-read">
              Page {reading.page} of {reading.pages}
            </span>
            <span class="flm-pdf-zoom">
              <button type="button" aria-label="Zoom out" title="Zoom out" disabled={steppedZoom(reading.zoom, -1) === reading.zoom}
                onClick={() => zoom('out')}>
                <Icon name="zoom-out" size={14} />
              </button>
              <span class="flm-pdf-zoom-value">{percent(reading.zoom)}</span>
              <button type="button" aria-label="Zoom in" title="Zoom in" disabled={steppedZoom(reading.zoom, 1) === reading.zoom}
                onClick={() => zoom('in')}>
                <Icon name="zoom-in" size={14} />
              </button>
            </span>
          </>
        )}
      </div>
      <div ref={scroller} class="flm-pdf-view" tabIndex={0} role="region" aria-label="PDF output" />
    </main>
  );
}
