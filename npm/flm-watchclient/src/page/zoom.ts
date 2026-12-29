// The zoom of the page in the tools page's frame. The tools page owns the level, and sends it
// with `attach` and with each `zoom` message; the page script sets it as the CSS property
// `zoom` of the page's root element, so that the page is laid out again at the frame's
// width, with its lengths and its text scaled. A page that is not in the tools page's frame
// is never zoomed: the browser's own zoom applies to it.
//
// When the page loads anew, `attach` arrives only after the page's `load` event. So that the
// page does not show at 100% in between, the page script keeps the last level it set in the
// window's session storage, which the frame keeps across the loads of its page, and sets
// that level as soon as it starts in the tools page's frame.
//
// The zoom keys pressed in the page go to the tools page while the page script takes the
// tools page's keys (`takesKeys`).

import { PREFIX } from '../shared/protocol';
import type { Box, Point } from '../shared/zoom';
import { placeIn, scrollKeeping, zoomKey } from '../shared/zoom';
import { scrollsWithPage } from './scrolling';
import { post, takesKeys } from './tools';

/** The key of the window's session storage that holds the last level set. */
const STORED = 'flm-preview-zoom';

/** Sets `zoom` on the page's root element; at 1, the page's own style is left as it is. */
function setRoot(zoom: number): void {
  const root = document.documentElement;
  if (zoom === 1) root.style.removeProperty('zoom');
  else root.style.setProperty('zoom', String(zoom));
}

/**
 * Whether the page is in the tools page's frame: the window around the page's is of the
 * page's origin, at one of the server's own addresses.
 */
function inToolsFrame(): boolean {
  if (window.parent === window) return false;
  try {
    return window.parent.location.pathname.startsWith(PREFIX);
  } catch {
    // The address of a window of another origin cannot be read: it is not the tools page.
    return false;
  }
}

/** Sets the level kept in the window's session storage, when the page is in the tools page's frame. */
export function restoreZoom(): void {
  if (!inToolsFrame()) return;
  let stored: string | null = null;
  try {
    stored = window.sessionStorage.getItem(STORED);
  } catch {
    // A window whose storage is not available keeps no level.
  }
  const zoom = stored === null ? NaN : Number(stored);
  if (Number.isFinite(zoom) && zoom > 0) setRoot(zoom);
}

/** The place and size of `element` in the page, in the window's CSS pixels. */
function boxOf(element: Element): Box {
  const rect = element.getBoundingClientRect();
  return { left: rect.left + window.scrollX, top: rect.top + window.scrollY, width: rect.width, height: rect.height };
}

/**
 * The place of the reader: the innermost element at the middle of the window that moves with
 * the page, and the place of the middle in it; `null` when there is none.
 */
function readingPlace(): { element: Element; place: Point; point: Point } | null {
  const point = { x: window.innerWidth / 2, y: window.innerHeight / 2 };
  const element = document.elementsFromPoint(point.x, point.y).find((each) => scrollsWithPage(each));
  if (element === undefined) return null;
  return { element, place: placeIn(boxOf(element), { x: window.scrollX, y: window.scrollY }, point), point };
}

/**
 * Sets the level `zoom`, and keeps it in the window's session storage. With `keep`, the
 * place of the element at the middle of the window comes back to the middle once the page
 * is laid out at the level, in the same task, so that the page is not drawn in between; the
 * window scrolls there at once, also on a page whose style asks for smooth scrolling. A
 * window scrolled to the page's top stays at the top: only the horizontal place is kept.
 */
export function setZoom(zoom: number, keep: boolean): void {
  const held = keep ? readingPlace() : null;
  const atTop = window.scrollY === 0;
  setRoot(zoom);
  if (held !== null) {
    const scroll = scrollKeeping(boxOf(held.element), held.place, held.point);
    window.scrollTo({ left: scroll.x, top: atTop ? 0 : scroll.y, behavior: 'instant' });
  }
  try {
    window.sessionStorage.setItem(STORED, String(zoom));
  } catch {
    // A window whose storage is not available keeps no level.
  }
}

/**
 * Sends the zoom keys pressed in the page to the tools page, while the page script takes the
 * tools page's keys; the browser then does not zoom the page.
 */
export function startZoomKeys(): void {
  window.addEventListener('keydown', (event) => {
    const action = zoomKey(event);
    if (action === null || !takesKeys()) return;
    event.preventDefault();
    post({ type: 'zoom-asked', action });
  }, true);
}
