// The pages of a PDF file, drawn by pdf.js into a scrolling element: one under the other,
// each a canvas with the text layer above it, so that the text can be selected, and the layer
// of its links above that (`pdf-links.ts`). A page is drawn when it comes near the visible
// part, and its drawing is released when it moves away from it, so that only the pages near
// the view hold a canvas; its links are read when it is first drawn, and stay. A link to
// another place of the file scrolls there, once the view is told of the jump, for its
// history. A changed file is drawn beside the one shown, which stays until the changed pages
// at the reading position are drawn; the reading position (the page and the place in it) and
// the zoom are kept across files. The wheel turned with Ctrl or Cmd held, a pinch that Chrome
// and Firefox report as wheel events, and a pinch that WebKit reports as gesture events
// change the zoom about the point under the pointer: the pages are resized while the zoom
// changes, at most once an animation frame, and drawn again once the wheel rests or the pinch
// ends. A page's size follows from its own size and from one custom property of the
// scrolling element, which the style sheet reads, so that a change of the zoom writes one
// style whatever the number of pages.

import type * as PdfJs from 'pdfjs-dist';
import type { PDFDocumentProxy, PDFPageProxy, PageViewport, RenderTask, TextLayer } from 'pdfjs-dist';
import { PDFJS, PDFJS_FONTS, PDFJS_WORKER } from '../../shared/protocol';
import { zoomPercent } from '../../shared/viewer';
import type { Box, Point, ZoomAction } from '../../shared/zoom';
import { placeIn, scrollKeeping } from '../../shared/zoom';
import { ZOOMS, boundedZoom, wheelPixels, zoomAfter } from '../state/zoom';
import type { Annotation, InnerLink, Place } from './pdf-links';
import { destinationFraction, destinationOf, linkLayer, namedPage } from './pdf-links';

type Library = typeof PdfJs;

/** The CSS pixels of a PDF unit at the zoom 1: a PDF unit is 1/72 in, a CSS pixel 1/96 in. */
const CSS_UNITS = 96 / 72;

/** The margin around the pages, in CSS pixels, as the stylesheet sets it. */
const MARGIN = 24;

/**
 * The pixels of wheel delta that multiply the zoom by e: a notch of a mouse's wheel (100
 * pixels in most browsers) multiplies or divides the zoom by e^(1/3), about 1.4, which is
 * two to three steps of `ZOOMS` near the zoom 1, where a step is a factor of 1.1 to 1.25.
 */
const WHEEL_PIXELS_PER_E = 300;

/**
 * The pixels of wheel delta that multiply the zoom by e under a pinch that Chrome or Firefox
 * reports as wheel events: the factor that their own zoom of a page gives the same deltas,
 * so that the pages follow the fingers.
 */
const PINCH_PIXELS_PER_E = 100;

/** The time, in milliseconds, after the last change by the wheel, at which the pages are drawn again. */
const REST_MS = 200;

/**
 * The most pixels that a page's canvas holds, and the most pixels of its width or of its
 * height: the defaults of the viewer of pdf.js (`maxCanvasPixels`, `maxCanvasDim`). A page
 * that would need more at the zoom shown is drawn with fewer pixels, and the stylesheet
 * stretches the canvas to the page's size.
 */
const MAX_CANVAS_PIXELS = 2 ** 25;
const MAX_CANVAS_SIDE = 32767;

/**
 * The pixels of a page's canvas per CSS pixel, for a page of `width` by `height` CSS pixels
 * and the device's pixel ratio `ratio`: `ratio`, or less when the canvas would otherwise
 * hold more than `MAX_CANVAS_PIXELS` pixels, or be wider or higher than `MAX_CANVAS_SIDE`.
 */
export function canvasRatio(width: number, height: number, ratio: number): number {
  const area = width * height;
  const side = Math.max(width, height);
  const byArea = area > 0 ? Math.sqrt(MAX_CANVAS_PIXELS / area) : Infinity;
  const bySide = side > 0 ? MAX_CANVAS_SIDE / side : Infinity;
  return Math.min(ratio, byArea, bySide);
}

/** The fields of a wheel event that tell what it does to the zoom. */
export type Wheel = Pick<WheelEvent, 'deltaX' | 'deltaY' | 'deltaMode' | 'ctrlKey' | 'metaKey'>;

/** What the view knows beside a wheel event: whether the Ctrl key is held, whether a pinch reported as gesture events is under way. */
export interface WheelContext {
  ctrlHeld: boolean;
  pinching: boolean;
}

/**
 * Whether `wheel` is a pinch that Chrome or Firefox reports as a wheel event: Ctrl set while
 * no Ctrl key is held, pixel deltas and no sideways delta, as the viewer of pdf.js tells them
 * apart. Cmd always means a wheel.
 */
function isPinch(wheel: Wheel, ctrlHeld: boolean): boolean {
  return wheel.ctrlKey && !wheel.metaKey && !ctrlHeld && wheel.deltaMode === 0 && wheel.deltaX === 0;
}

/**
 * The factor by which `wheel` multiplies the zoom, `null` when it scrolls (neither Ctrl nor
 * Cmd is set), given `context` and the height of a page of the view. A pinch reported as a
 * wheel follows the fingers; a wheel turned with Ctrl or Cmd held changes the zoom more
 * gently. Either is exponential in the delta, so that opposite deltas cancel, and smaller
 * than 1 for a positive delta (the wheel turned toward the reader, the fingers brought
 * together). While a pinch reported as gesture events is under way, a wheel event with Ctrl
 * belongs to the same pinch: its factor is 1, so that it changes nothing.
 */
export function wheelFactor(wheel: Wheel, context: WheelContext, pageHeight: number): number | null {
  if (!(wheel.ctrlKey || wheel.metaKey)) return null;
  if (context.pinching && wheel.ctrlKey) return 1;
  if (isPinch(wheel, context.ctrlHeld)) return Math.exp(-wheel.deltaY / PINCH_PIXELS_PER_E);
  return Math.exp(-wheelPixels(wheel.deltaY, wheel.deltaMode, pageHeight) / WHEEL_PIXELS_PER_E);
}

/**
 * The fields that the view reads of the gesture events of WebKit (`gesturestart`,
 * `gesturechange`, `gestureend`), which the DOM's standard definitions do not declare:
 * `scale` is the scale of the pinch since it began. Each is read as possibly missing.
 */
interface GestureEvent extends UIEvent {
  readonly scale?: unknown;
  readonly clientX?: unknown;
  readonly clientY?: unknown;
}

/** Whether `value` is a finite number. */
function finite(value: unknown): value is number {
  return typeof value === 'number' && Number.isFinite(value);
}

let loading: Promise<Library> | null = null;

/** pdf.js, loaded from the server the first time a PDF is shown; tried again after a failure. */
export function loadPdfJs(): Promise<Library> {
  if (loading === null) {
    // An address held as a `string`, so that neither the type checker nor the bundler looks
    // for the module among the sources.
    const address: string = PDFJS;
    loading = (import(address) as Promise<Library>).then((library) => {
      library.GlobalWorkerOptions.workerSrc = PDFJS_WORKER;
      return library;
    });
    loading.catch(() => {
      loading = null;
    });
  }
  return loading;
}

/** What the view shows: the page read, the number of pages, the zoom. */
export interface Reading {
  page: number;
  pages: number;
  zoom: number;
}

/** What failed, as the pages report it: showing the file (drawing a page), or following a link. */
export type Failure = 'show' | 'follow';

/** A page of the file, its element, and the drawing it shows. */
interface Page {
  proxy: PDFPageProxy;
  element: HTMLDivElement;
  /** The size of the page in PDF units, rotated as the file says. */
  width: number;
  height: number;
  /** The zoom of the drawing shown; `null` before the first. */
  drawn: number | null;
  /** The drawing under way, and the zoom it is for. */
  drawing: { zoom: number; task: RenderTask | null; text: TextLayer | null } | null;
  /** The layer of the page's links, made at its first drawing; `null` before it. */
  links: HTMLDivElement | null;
}

/** The place (`Place`) at the top of the visible part, and how far the view is scrolled sideways, in CSS pixels. */
interface Position extends Place {
  left: number;
}

/** A change of the zoom wanted, which the next animation frame applies: the zoom, and the point of the visible part to keep in place, if any. */
interface Wanted {
  zoom: number;
  point: Point | null;
}

/** A pinch reported as gesture events, under way: the zoom it started from, `null` when it started before a file was shown. */
interface Pinch {
  from: number | null;
}

/** A file, the element that holds its pages, and its pages. */
interface Sheet {
  file: PDFDocumentProxy;
  element: HTMLDivElement;
  pages: Page[];
}

export class PdfPages {
  private readonly scroller: HTMLElement;
  private readonly report: (reading: Reading) => void;
  private readonly failed: (error: unknown, failure: Failure) => void;
  private readonly zoomed: (zoom: number | null) => void;
  private readonly jumping: (from: Place, to: Place) => void;
  private readonly observer: IntersectionObserver;
  private library: Library | null = null;
  private sheet: Sheet | null = null;
  /** The zoom the pages are sized for; `null` until the first file is shown, which sets it. */
  private zoom: number | null = null;
  /**
   * The level of the viewer settings (`follow`), at which the first file shows; `null` for
   * the zoom that fits the first page to the view's width (`fitted`).
   */
  private setting: number | null = null;
  /** The change of the zoom that the next animation frame applies, and that frame; `null` when none is wanted. */
  private wanted: Wanted | null = null;
  private frame: number | null = null;
  /** Counts the files given, so that a file given later replaces the drawing of one before it. */
  private given = 0;
  private closed = false;
  /** The timer that draws the pages again once the wheel rests; `null` when none runs. */
  private resting: ReturnType<typeof setTimeout> | null = null;
  /** The pinch reported as gesture events that is under way; `null` outside one. */
  private pinch: Pinch | null = null;
  /**
   * Whether the Ctrl key is held, as the window's key events tell it. Chrome and Firefox set
   * `ctrlKey` on the wheel events of a pinch too, while no key is held: the key's own state
   * tells the two apart.
   */
  private ctrlHeld = false;
  /** The pointer's last place over the view, in client coordinates; `null` when it is outside. */
  private pointer: Point | null = null;

  /**
   * The pages drawn into `scroller`, which tells `report` what it shows, `failed` of a page
   * that pdf.js could not draw (`'show'`) and of a link it could not follow (`'follow'`),
   * `zoomed` of each change of the zoom by a command, the wheel or a pinch (the zoom chosen,
   * or `null` for the reset to the zoom that fits), and `jumping` of each jump by a link,
   * before it scrolls: from the reading position to the place of the link.
   */
  constructor(
    scroller: HTMLElement,
    report: (reading: Reading) => void,
    failed: (error: unknown, failure: Failure) => void,
    zoomed: (zoom: number | null) => void,
    jumping: (from: Place, to: Place) => void,
  ) {
    this.scroller = scroller;
    this.report = report;
    this.failed = failed;
    this.zoomed = zoomed;
    this.jumping = jumping;
    // Pages are drawn when they come within one height of the view of the visible part, and
    // released when they leave it; a page's element keeps its size, so nothing moves. While
    // the wheel changes the zoom, and during a pinch, no page is drawn: they are once the
    // wheel rests or the pinch ends.
    this.observer = new IntersectionObserver((entries) => {
      for (const entry of entries) {
        const page = this.sheet?.pages.find((candidate) => candidate.element === entry.target);
        if (page === undefined) continue;
        if (!entry.isIntersecting) release(page);
        else if (this.resting === null && this.pinch === null) this.draw(page).catch((error: unknown) => this.failed(error, 'show'));
      }
    }, { root: scroller, rootMargin: '100% 0px' });
    scroller.addEventListener('scroll', this.scrolled, { passive: true });
    // Not passive: the wheel with Ctrl or Cmd, and a pinch, would otherwise zoom the whole page.
    scroller.addEventListener('wheel', this.wheeled, { passive: false });
    scroller.addEventListener('gesturestart', this.pinchStarted, { passive: false });
    scroller.addEventListener('gesturechange', this.pinchChanged, { passive: false });
    scroller.addEventListener('gestureend', this.pinchEnded, { passive: false });
    scroller.addEventListener('pointermove', this.pointed, { passive: true });
    scroller.addEventListener('pointerleave', this.pointerLeft, { passive: true });
    window.addEventListener('keydown', this.keyed);
    window.addEventListener('keyup', this.keyed);
    window.addEventListener('blur', this.blurred);
  }

  /**
   * Shows the PDF file `data`: its pages are drawn beside those shown, which stay until the
   * pages at the reading position are drawn. Rejects when pdf.js cannot read the file; the
   * pages shown then stay.
   */
  async show(library: Library, data: Uint8Array): Promise<void> {
    const given = ++this.given;
    this.library = library;
    const file = await library.getDocument({ data, standardFontDataUrl: PDFJS_FONTS }).promise;
    try {
      await this.replace(library, given, file);
    } catch (error) {
      void file.loadingTask.destroy();
      throw error;
    }
  }

  /** Draws the pages of `file`, the file given `given`th, and shows them in place of those shown. */
  private async replace(library: Library, given: number, file: PDFDocumentProxy): Promise<void> {
    if (given !== this.given || this.closed) {
      void file.loadingTask.destroy();
      return;
    }
    const proxies = await Promise.all(Array.from({ length: file.numPages }, (_, index) => file.getPage(index + 1)));
    const element = document.createElement('div');
    element.className = 'flm-pdf-pages';
    const pages = proxies.map((proxy): Page => {
      const { width, height } = proxy.getViewport({ scale: 1 });
      const page: Page = { proxy, element: document.createElement('div'), width, height, drawn: null, drawing: null, links: null };
      page.element.className = 'flm-pdf-page';
      page.element.dataset.page = String(proxy.pageNumber);
      // The style sheet sizes the page from these and from the zoom of the scrolling element.
      page.element.style.setProperty('--page-width', `${width}px`);
      page.element.style.setProperty('--page-height', `${height}px`);
      element.append(page.element);
      return page;
    });
    const zoom = this.zoom ?? this.setting ?? this.fitted(pages[0]);
    // The pages at the reading position are drawn before they replace those shown.
    const before = this.position();
    const at = before === null ? 0 : Math.min(before.index, pages.length - 1);
    await Promise.all(pages.slice(Math.max(0, at - 1), at + 2).map((page) => this.drawAt(library, page, zoom)));
    if (given !== this.given || this.closed) {
      void file.loadingTask.destroy();
      return;
    }
    // A zoom chosen while the pages were drawn applies to them, as the pages shown are sized
    // for it; before the first file, so does a level of the viewer settings that changed.
    const chosen = this.zoom ?? this.setting ?? this.fitted(pages[0]);
    if (this.zoom === null) this.scale(chosen);
    // The reading position as it is now: the view can have scrolled while the pages were drawn.
    const position = this.position();
    const shown = this.sheet;
    if (shown !== null) {
      for (const page of shown.pages) {
        this.observer.unobserve(page.element);
        giveUp(page);
      }
      shown.element.replaceWith(element);
      void shown.file.loadingTask.destroy();
    } else {
      this.scroller.append(element);
    }
    this.zoom = chosen;
    this.sheet = { file, element, pages };
    if (position !== null) this.restore(position);
    for (const page of pages) this.observer.observe(page.element);
    this.scrolled();
  }

  /** Changes the zoom and draws the pages at it; the page read stays at the top of the visible part. */
  private setZoom(zoom: number): void {
    this.zoomTo(zoom, null);
  }

  /**
   * Runs the zoom command `action` once a file is shown: one step of the levels in or out
   * from the zoom of the last change wanted, so that each of several commands within one
   * animation frame makes its step, or back to the zoom that fits the file's first page to
   * the view's width (`fitted`).
   */
  command(action: ZoomAction): void {
    const zoom = this.wantedZoom();
    if (this.sheet === null || zoom === null) return;
    const after = zoomAfter(zoom, action, this.fitted(this.sheet.pages[0]));
    this.setZoom(after);
    this.zoomed(action === 'reset' ? null : after);
  }

  /**
   * Takes `zoom`, the level of the viewer settings, `null` for the zoom that fits the first
   * page to the view's width: the first file shows at it, and once a file is shown, the zoom
   * changes to it as `setZoom` changes it, unless the zoom wanted rounds to the same whole
   * percent.
   */
  follow(zoom: number | null): void {
    this.setting = zoom;
    const wanted = this.wantedZoom();
    if (this.sheet === null || wanted === null) return;
    const level = zoom ?? this.fitted(this.sheet.pages[0]);
    if (zoomPercent(level) !== zoomPercent(wanted)) this.setZoom(level);
  }

  /**
   * Changes the zoom, the one way the buttons, the wheel and a pinch change it: the next
   * animation frame applies the last change wanted. With `point` (a point of the visible
   * part, from its top left corner), the place of the page under it stays under it, and the
   * pages are drawn again once the wheel rests or the pinch ends; without it, the page read
   * stays at the top of the visible part, and the pages are drawn at once. A change to the
   * zoom wanted changes nothing.
   */
  private zoomTo(zoom: number, point: Point | null): void {
    if (this.sheet === null || this.zoom === null || zoom === this.wantedZoom()) return;
    this.wanted = { zoom, point };
    this.frame ??= requestAnimationFrame(this.apply);
  }

  /** Changes the zoom by the wheel or a pinch (`zoomTo`), and tells `zoomed` of it. */
  private choose(zoom: number, point: Point): void {
    if (this.sheet === null || this.zoom === null) return;
    this.zoomTo(zoom, point);
    this.zoomed(zoom);
  }

  /** The zoom of the last change wanted, or the zoom when none is; `null` before the first file. */
  private wantedZoom(): number | null {
    return this.wanted?.zoom ?? this.zoom;
  }

  /**
   * Applies the change of the zoom wanted: one style written, the layout read once after it,
   * then the scroll offsets written.
   */
  private readonly apply = (): void => {
    this.frame = null;
    const wanted = this.wanted;
    this.wanted = null;
    if (wanted === null || this.sheet === null || this.zoom === null || wanted.zoom === this.zoom) return;
    const { zoom, point } = wanted;
    const position = point === null ? this.position() : null;
    const held = point === null ? null : this.placeAt(point);
    this.zoom = zoom;
    this.scale(zoom);
    if (position !== null) this.restore(position);
    if (held !== null) {
      const scroll = scrollKeeping(boxOf(held.page), held.place, held.point);
      this.scroller.scrollLeft = scroll.x;
      this.scroller.scrollTop = scroll.y;
    }
    if (point === null) this.redraw();
    else if (this.pinch === null) {
      if (this.resting !== null) clearTimeout(this.resting);
      this.resting = setTimeout(() => this.redraw(), REST_MS);
    }
    this.scrolled();
  };

  /** Applies the change of the zoom wanted at once, rather than at the next animation frame. */
  private flush(): void {
    if (this.frame !== null) cancelAnimationFrame(this.frame);
    this.apply();
  }

  /**
   * Sizes the pages for `zoom`: the style sheet derives each page's size, and the text layer
   * of pdf.js its sizes, from the scale this sets on the scrolling element.
   */
  private scale(zoom: number): void {
    this.scroller.style.setProperty('--total-scale-factor', String(zoom * CSS_UNITS));
  }

  /** Draws the pages near the visible part at the zoom: observed again, they are reported. */
  private redraw(): void {
    if (this.resting !== null) clearTimeout(this.resting);
    this.resting = null;
    const pages = this.sheet?.pages ?? [];
    for (const page of pages) this.observer.unobserve(page.element);
    for (const page of pages) this.observer.observe(page.element);
  }

  /**
   * The page under `point` of the visible part (the last page whose top lies above it), and
   * the place of the point in it; `null` when no page is shown.
   */
  private placeAt(point: Point): { page: Page; place: Point; point: Point } | null {
    const pages = this.sheet?.pages ?? [];
    if (pages.length === 0) return null;
    const y = this.scroller.scrollTop + point.y;
    let page = pages[0];
    for (const candidate of pages) {
      if (candidate.element.offsetTop <= y) page = candidate;
      else break;
    }
    const scroll = { x: this.scroller.scrollLeft, y: this.scroller.scrollTop };
    return { page, place: placeIn(boxOf(page), scroll, point), point };
  }

  /**
   * The point of the visible part to keep in place under a change of the zoom by an event at
   * the client coordinates `x` and `y`: that point when they are finite numbers; otherwise
   * the pointer's last place over the view, or the view's middle.
   */
  private pointKept(x: unknown, y: unknown): Point {
    const client = finite(x) && finite(y) ? { x, y } : this.pointer;
    if (client === null) return { x: this.scroller.clientWidth / 2, y: this.scroller.clientHeight / 2 };
    const bounds = this.scroller.getBoundingClientRect();
    return { x: client.x - bounds.left - this.scroller.clientLeft, y: client.y - bounds.top - this.scroller.clientTop };
  }

  /**
   * The wheel with Ctrl or Cmd, and a pinch that Chrome or Firefox reports as wheel events,
   * change the zoom once a file is shown; the wheel alone scrolls.
   */
  private readonly wheeled = (event: WheelEvent): void => {
    const context = { ctrlHeld: this.ctrlHeld, pinching: this.pinch !== null };
    const factor = wheelFactor(event, context, this.scroller.clientHeight);
    if (factor === null) return;
    event.preventDefault();
    const zoom = this.wantedZoom();
    if (zoom === null) return;
    this.choose(boundedZoom(zoom * factor), this.pointKept(event.clientX, event.clientY));
  };

  /**
   * A pinch reported as gesture events begins: no page is drawn until it ends. It keeps the
   * zoom it starts from, `null` while no file is shown, so that the pinch then changes
   * nothing.
   */
  private readonly pinchStarted = (event: Event): void => {
    event.preventDefault();
    if (this.resting !== null) clearTimeout(this.resting);
    this.resting = null;
    this.pinch = { from: this.wantedZoom() };
  };

  /** A pinch multiplies the zoom it started from by its scale, about its center. */
  private readonly pinchChanged = (event: Event): void => {
    event.preventDefault();
    const from = this.pinch?.from ?? null;
    const gesture = event as GestureEvent;
    if (from === null || !finite(gesture.scale) || gesture.scale <= 0) return;
    this.choose(boundedZoom(from * gesture.scale), this.pointKept(gesture.clientX, gesture.clientY));
  };

  /** A pinch ends: the zoom stays as it left it, and the pages are drawn at it. */
  private readonly pinchEnded = (event: Event): void => {
    event.preventDefault();
    this.endPinch();
  };

  /** Ends the pinch under way, if any: the zoom stays as it left it, and the pages are drawn at it. */
  private endPinch(): void {
    if (this.pinch === null) return;
    this.pinch = null;
    this.flush();
    this.redraw();
  }

  /**
   * The pointer moves over the view: its place is kept for a change of the zoom by an event
   * that gives no coordinates.
   */
  private readonly pointed = (event: PointerEvent): void => {
    this.pointer = { x: event.clientX, y: event.clientY };
  };

  /**
   * The pointer leaves the view: a change of the zoom by an event that gives no coordinates
   * keeps the view's middle in place.
   */
  private readonly pointerLeft = (): void => {
    this.pointer = null;
  };

  /**
   * A key is pressed or released: the Ctrl key's state is followed as the viewer of pdf.js
   * follows it, by the window's key events.
   */
  private readonly keyed = (event: KeyboardEvent): void => {
    if (event.key === 'Control') this.ctrlHeld = event.type === 'keydown';
  };

  /**
   * The window loses the focus, which can hide the release of the Ctrl key and the end of a
   * pinch: the key is taken as released, and the pinch under way ends.
   */
  private readonly blurred = (): void => {
    this.ctrlHeld = false;
    this.endPinch();
  };

  /** Ends the drawing and lets pdf.js free the file. */
  close(): void {
    this.closed = true;
    if (this.resting !== null) clearTimeout(this.resting);
    this.resting = null;
    if (this.frame !== null) cancelAnimationFrame(this.frame);
    this.frame = null;
    this.wanted = null;
    this.observer.disconnect();
    this.scroller.removeEventListener('scroll', this.scrolled);
    this.scroller.removeEventListener('wheel', this.wheeled);
    this.scroller.removeEventListener('gesturestart', this.pinchStarted);
    this.scroller.removeEventListener('gesturechange', this.pinchChanged);
    this.scroller.removeEventListener('gestureend', this.pinchEnded);
    this.scroller.removeEventListener('pointermove', this.pointed);
    this.scroller.removeEventListener('pointerleave', this.pointerLeft);
    window.removeEventListener('keydown', this.keyed);
    window.removeEventListener('keyup', this.keyed);
    window.removeEventListener('blur', this.blurred);
    if (this.sheet !== null) void this.sheet.file.loadingTask.destroy();
    this.sheet = null;
  }

  /** The zoom at which `page` fits the width of the view, or 1 when it fits at 1; never below the least level. */
  private fitted(page: Page | undefined): number {
    if (page === undefined) return 1;
    const room = this.scroller.clientWidth - 2 * MARGIN;
    const width = page.width * CSS_UNITS;
    if (room <= 0 || width <= room) return 1;
    return Math.max(ZOOMS[0], Math.floor((room / width) * 100) / 100);
  }

  /** Draws `page` at the zoom of the view, unless it shows that zoom or is being drawn at it. */
  private draw(page: Page): Promise<void> {
    if (this.zoom === null || this.library === null) return Promise.resolve();
    return this.drawAt(this.library, page, this.zoom);
  }

  private async drawAt(library: Library, page: Page, zoom: number): Promise<void> {
    if (page.drawn === zoom || page.drawing?.zoom === zoom) return;
    giveUp(page);
    const drawing: NonNullable<Page['drawing']> = { zoom, task: null, text: null };
    page.drawing = drawing;
    const viewport: PageViewport = page.proxy.getViewport({ scale: zoom * CSS_UNITS });
    const ratio = canvasRatio(viewport.width, viewport.height, window.devicePixelRatio || 1);
    const canvas = document.createElement('canvas');
    canvas.width = Math.floor(viewport.width * ratio);
    canvas.height = Math.floor(viewport.height * ratio);
    const text = document.createElement('div');
    text.className = 'textLayer';
    try {
      drawing.task = page.proxy.render({ canvas, viewport, transform: ratio === 1 ? undefined : [ratio, 0, 0, ratio, 0, 0] });
      await drawing.task.promise;
      if (page.drawing !== drawing) return;
      drawing.text = new library.TextLayer({ textContentSource: page.proxy.streamTextContent(), container: text, viewport });
      await drawing.text.render();
      if (page.links === null) {
        const annotations = (await page.proxy.getAnnotations({ intent: 'display' })) as Annotation[];
        if (page.drawing !== drawing) return;
        const follow = (link: InnerLink) => void this.followLink(page, link).catch((error: unknown) => this.failed(error, 'follow'));
        page.links = linkLayer(annotations, library.AnnotationType.LINK, page.proxy.getViewport({ scale: 1 }), follow);
      }
    } catch (error) {
      // A drawing given up for a later one, or for a closed file, is not a failure.
      if (page.drawing !== drawing || this.closed) return;
      throw error;
    }
    if (page.drawing !== drawing) return;
    page.drawing = null;
    page.drawn = zoom;
    page.element.replaceChildren(canvas, text, ...linksOf(page));
  }

  /** The place at the top of the visible part; `null` when no page is shown. */
  private position(): Position | null {
    const pages = this.sheet?.pages ?? [];
    if (pages.length === 0) return null;
    const top = this.scroller.scrollTop;
    let index = pages.findIndex((page) => page.element.offsetTop + page.element.offsetHeight > top);
    if (index < 0) index = pages.length - 1;
    const { offsetTop, offsetHeight } = pages[index].element;
    const fraction = offsetHeight > 0 ? Math.max(0, (top - offsetTop) / offsetHeight) : 0;
    return { index, fraction, left: this.scroller.scrollLeft };
  }

  /** The reading position: the page at the top of the visible part, and how far down it; `null` when no page is shown. */
  place(): Place | null {
    const position = this.position();
    return position === null ? null : { index: position.index, fraction: position.fraction };
  }

  /**
   * Scrolls the place `place` to the top of the visible part, sideways as it is: on the last
   * page when the file has fewer pages, as the reading position after a build.
   */
  goTo(place: Place): void {
    this.restore({ ...place, left: this.scroller.scrollLeft });
  }

  /**
   * Follows the link `link` of the page `page`: resolves the place it goes to, tells
   * `jumping` of the jump, and scrolls there. A link to a destination that the file does not
   * hold does nothing; so does a link of a file replaced before the link is resolved, whose
   * failure to resolve is then not reported.
   */
  private async followLink(page: Page, link: InnerLink): Promise<void> {
    const sheet = this.sheet;
    const from = sheet?.pages.indexOf(page) ?? -1;
    if (sheet === null || from < 0) return;
    let to: Place | null;
    try {
      to = await this.placeOf(sheet, from, link);
    } catch (error) {
      if (this.sheet !== sheet) return;
      throw error;
    }
    const now = this.place();
    if (to === null || now === null || this.sheet !== sheet) return;
    this.jumping(now, to);
    this.goTo(to);
  }

  /** The place that the link `link` of the page `from` of `sheet` goes to; `null` for none. */
  private async placeOf(sheet: Sheet, from: number, link: InnerLink): Promise<Place | null> {
    if ('action' in link) {
      const index = namedPage(link.action, from, sheet.pages.length);
      return index === null ? null : { index, fraction: 0 };
    }
    const target = await destinationOf(sheet.file, link.destination);
    const page = target === null ? undefined : sheet.pages[target.index];
    if (target === null || page === undefined) return null;
    return { index: target.index, fraction: destinationFraction(target.destination, page.proxy.getViewport({ scale: 1 })) };
  }

  private restore(position: Position): void {
    const pages = this.sheet?.pages ?? [];
    const page = pages[Math.min(position.index, pages.length - 1)];
    if (page === undefined) return;
    this.scroller.scrollTop = page.element.offsetTop + position.fraction * page.element.offsetHeight;
    this.scroller.scrollLeft = position.left;
  }

  /** Reports the page read: the last page whose top lies above a third of the visible part. */
  private readonly scrolled = (): void => {
    const sheet = this.sheet;
    if (sheet === null || this.zoom === null) return;
    const line = this.scroller.scrollTop + this.scroller.clientHeight / 3;
    let page = 1;
    for (const candidate of sheet.pages) {
      if (candidate.element.offsetTop <= line) page = candidate.proxy.pageNumber;
      else break;
    }
    this.report({ page, pages: sheet.pages.length, zoom: this.zoom });
  };
}

/** The place and size of the element of `page` in the scrolled content, as laid out. */
function boxOf(page: Page): Box {
  const { offsetLeft, offsetTop, offsetWidth, offsetHeight } = page.element;
  return { left: offsetLeft, top: offsetTop, width: offsetWidth, height: offsetHeight };
}

/** Cancels the drawing under way of `page`, if any; the drawing then ends as given up. */
function giveUp(page: Page): void {
  page.drawing?.task?.cancel();
  page.drawing?.text?.cancel();
  page.drawing = null;
}

/** The layer of the links of `page`, as a list of none or one element. */
function linksOf(page: Page): HTMLDivElement[] {
  return page.links === null ? [] : [page.links];
}

/** Gives up the drawing of `page` and removes the one it shows, keeping its links; its element keeps its size. */
function release(page: Page): void {
  giveUp(page);
  if (page.drawn === null) return;
  page.drawn = null;
  page.element.replaceChildren(...linksOf(page));
}
