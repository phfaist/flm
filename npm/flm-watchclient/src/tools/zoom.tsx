// The zoom of the output view shown. The HTML output and the text view share one level,
// which the tools page owns and the page in the frame follows (`PROTOCOL.md`, "The zoom");
// the PDF view has a level of its own, which it follows and changes (`views/pdf.tsx`). The
// view shown makes its level the one that the commands act on (`useViewZoom`): the zoom
// keys pressed in the tools page or in the frame, and the status bar's label, which shows
// the level, resets it when clicked, and steps it when the wheel turns over it. With no
// output shown, the keys are taken and do nothing, and the label is hidden. The levels are
// the viewer settings `html_zoom` and `pdf_zoom`: a change shows at once and is stored
// `STORE_DELAY_MS` after the last one; until it is stored, the level of a `viewer` message
// does not replace it, and afterwards it does (`followViewer`), so that a change made in
// another tools page shows here.

import { signal } from '@preact/signals';
import { useEffect, useLayoutEffect, useRef } from 'preact/hooks';
import type { ViewerSettings } from '../shared/viewer';
import { zoomPercent } from '../shared/viewer';
import type { ZoomAction } from '../shared/zoom';
import { zoomKey } from '../shared/zoom';
import { inspectZoomed } from './inspect';
import { storeViewer } from './requests';
import { DelayedStore, percent, wheelSteps, zoomAfter } from './state/zoom';
import { toPage } from './views/channel';

/** The level of the HTML output and of the text view: 1 for 100%. */
export const htmlZoom = signal(1);

/** The storing of `htmlZoom`. */
const htmlStore = new DelayedStore<number>((zoom) => storeViewer({ html_zoom: zoomPercent(zoom) }));

/**
 * Shows the level `zoom` of the HTML output and of the text view: the page in the frame
 * follows it, and the Inspect card closes, since the element it shows has moved.
 */
function showHtmlZoom(zoom: number): void {
  if (zoom === htmlZoom.peek()) return;
  htmlZoom.value = zoom;
  inspectZoomed();
  toPage({ type: 'zoom', zoom });
}

/** Sets the level of the HTML output and of the text view, the author's change: shown at once, and stored. */
export function setHtmlZoom(zoom: number): void {
  if (zoom === htmlZoom.peek()) return;
  showHtmlZoom(zoom);
  htmlStore.change(zoom);
}

/** Runs the command `action` on the level of the HTML output and of the text view; the reset is 100%. */
export function zoomHtml(action: ZoomAction): void {
  setHtmlZoom(zoomAfter(htmlZoom.peek(), action, 1));
}

/**
 * The level of a PDF output, 1 for 100%, or `null` for the level that fits the first page to
 * the view, which the PDF view shows (`views/pdf.tsx`).
 */
export const pdfZoom = signal<number | null>(null);

/** The storing of `pdfZoom`, in whole percent, or `null`. */
const pdfStore = new DelayedStore<number | null>((zoom) => storeViewer({ pdf_zoom: zoom === null ? null : zoomPercent(zoom) }));

/** Sets the level of a PDF output, the author's change in the PDF view: stored; `null` for the reset. */
export function setPdfZoom(zoom: number | null): void {
  if (zoom === pdfZoom.peek()) return;
  pdfZoom.value = zoom;
  pdfStore.change(zoom);
}

/**
 * Takes the levels of the viewer settings `settings`, those of the last `hello` or `viewer`:
 * each level becomes its setting, unless a change of that level waits to be stored or is
 * being stored.
 */
export function followViewer(settings: ViewerSettings): void {
  if (!htmlStore.busy) showHtmlZoom(settings.htmlZoom);
  if (!pdfStore.busy) pdfZoom.value = settings.pdfZoom;
}

/** The zoom of the view shown: its level, and the function that runs a command on it. */
interface ViewZoom {
  level: number;
  run: (action: ZoomAction) => void;
}

/** The zoom of the view shown, or `null` while no view shows an output. */
const shownZoom = signal<ViewZoom | null>(null);

/**
 * Makes `level` and `run` the zoom of the view shown, while the calling view is mounted and
 * `level` is not `null`; `run` must stay the same function.
 */
export function useViewZoom(level: number | null, run: (action: ZoomAction) => void): void {
  useLayoutEffect(() => {
    if (level === null) return undefined;
    const zoom = { level, run };
    shownZoom.value = zoom;
    return () => {
      if (shownZoom.peek() === zoom) shownZoom.value = null;
    };
  }, [level, run]);
}

/** Runs the command `action` on the level of the view shown; nothing while no view shows an output. */
export function zoomShown(action: ZoomAction): void {
  shownZoom.peek()?.run(action);
}

/**
 * Takes the zoom keys pressed in the tools page: each runs its command on the view shown, and
 * the browser does not zoom the whole page.
 */
export function takeZoomKeys(): void {
  window.addEventListener('keydown', (event) => {
    const action = zoomKey(event);
    if (action === null) return;
    event.preventDefault();
    zoomShown(action);
  }, true);
}

/**
 * The status bar's label: the level of the view shown, as `120%`. A click resets the level;
 * the wheel turned over the label steps it (`wheelSteps`), and does not scroll. Hidden while
 * no view shows an output.
 */
export function ZoomLevel() {
  const zoom = shownZoom.value;
  const button = useRef<HTMLButtonElement>(null);
  // The wheel's delta that made no step yet.
  const rest = useRef(0);
  const shown = zoom !== null;
  // Not passive, so that the wheel does not scroll.
  useEffect(() => {
    const element = button.current;
    if (element === null) return undefined;
    const wheeled = (event: WheelEvent) => {
      event.preventDefault();
      const counted = wheelSteps(rest.current, event, window.innerHeight);
      rest.current = counted.rest;
      if (counted.step !== 0) zoomShown(counted.step > 0 ? 'in' : 'out');
    };
    element.addEventListener('wheel', wheeled, { passive: false });
    return () => element.removeEventListener('wheel', wheeled);
  }, [shown]);
  if (zoom === null) return null;
  const text = percent(zoom.level);
  const title = `Zoom: ${text} (click to reset, scroll to zoom)`;
  return (
    <button ref={button} type="button" class="flm-zoom-level" title={title} aria-label={title} onClick={() => zoomShown('reset')}>
      {text}
    </button>
  );
}
