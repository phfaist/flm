// The links of the pages of the PDF view. The link annotations of a page become `<a>`
// elements in a layer above its text layer, placed in percent of the page's size, so that a
// change of the zoom moves nothing; they draw nothing of their own, no border included. A
// link to an address opens it in a new tab; only `http:`, `https:` and `mailto:` addresses
// become links. A link to a destination of the file, and a link that runs one of the named
// actions that go to another page, are followed by the view (`pdf-pages.ts`), which scrolls
// to the place that is resolved here: a page, and how far down it the destination lies.

import type { PDFDocumentProxy, PageViewport } from 'pdfjs-dist';

/** A place in the pages: the index of a page, and how far down it, as a fraction of its height. */
export interface Place {
  index: number;
  fraction: number;
}

/** Whether `value` is a place: an index that is a whole number, not negative, and a fraction from 0 to 1. */
export function isPlace(value: unknown): value is Place {
  if (typeof value !== 'object' || value === null) return false;
  const { index, fraction } = value as Record<string, unknown>;
  return typeof index === 'number' && Number.isInteger(index) && index >= 0
    && typeof fraction === 'number' && fraction >= 0 && fraction <= 1;
}

/** The protocols of the addresses that become links. */
const PROTOCOLS: readonly string[] = ['http:', 'https:', 'mailto:'];

/**
 * The address that a link to `url` opens, `null` when it becomes no link: `url` must be an
 * absolute address whose protocol is `http:`, `https:` or `mailto:`.
 */
export function linkAddress(url: unknown): string | null {
  if (typeof url !== 'string') return null;
  let address: URL;
  try {
    address = new URL(url);
  } catch {
    return null;
  }
  return PROTOCOLS.includes(address.protocol) ? address.href : null;
}

/**
 * A page as shown at the scale 1, as pdf.js's viewport gives it: its size, its rotation (0,
 * 90, 180 or 270 degrees), and the conversion of a point of the page's own coordinates (PDF
 * units, upward from the bottom) into the page as shown (CSS pixels at the scale 1, downward
 * from the top left corner), rotation included.
 */
export type PageFrame = Pick<PageViewport, 'width' | 'height' | 'rotation' | 'convertToViewportPoint'>;

/** A box in a page as shown, in percent of the page's width and height. */
export interface PercentBox {
  left: number;
  top: number;
  width: number;
  height: number;
}

/** The box of the rectangle `rect` (two opposite corners in the page's own coordinates, as pdf.js gives a link's) in the page `page` as shown. */
export function percentBox(rect: readonly number[], page: PageFrame): PercentBox {
  const [x1, y1, x2, y2] = rect;
  const [ax, ay] = page.convertToViewportPoint(x1, y1) as number[];
  const [bx, by] = page.convertToViewportPoint(x2, y2) as number[];
  return {
    left: (100 * Math.min(ax, bx)) / page.width,
    top: (100 * Math.min(ay, by)) / page.height,
    width: (100 * Math.abs(bx - ax)) / page.width,
    height: (100 * Math.abs(by - ay)) / page.height,
  };
}

/** A coordinate of a destination: `value` when it is a number, `null` when the destination leaves it out. */
function coordinate(value: unknown): number | null {
  return typeof value === 'number' && Number.isFinite(value) ? value : null;
}

/**
 * How far down the page `page` the explicit destination `destination` lies, as a fraction of
 * the page's height: the top of the part that it shows. `XYZ` gives a point, `FitH` and
 * `FitBH` a top, `FitV` and `FitBV` a left edge, `FitR` a rectangle; `Fit`, `FitB` and a
 * destination of another type, the page's top. On a page that is shown upright or upside
 * down, the top is given by the coordinate y, and on a page turned by a quarter turn, by the
 * coordinate x: when the destination leaves that coordinate out, the place is the page's top.
 */
export function destinationFraction(destination: readonly unknown[], page: PageFrame): number {
  const type: unknown = destination[1];
  const name = typeof type === 'object' && type !== null ? (type as Record<string, unknown>).name : undefined;
  const [a, b, c, d] = [2, 3, 4, 5].map((at) => coordinate(destination[at]));
  // The corners of the part shown, as pairs of (x, y), `null` where the destination leaves one out.
  let corners: (readonly [number | null, number | null])[];
  switch (name) {
    case 'XYZ':
      corners = [[a, b]];
      break;
    case 'FitH':
    case 'FitBH':
      corners = [[null, a]];
      break;
    case 'FitV':
    case 'FitBV':
      corners = [[a, null]];
      break;
    case 'FitR':
      corners = [[a, b], [c, d]];
      break;
    default:
      return 0;
  }
  // The coordinate that runs down the page as shown: y, or x on a page turned by a quarter turn.
  const down = page.rotation % 180 === 0 ? 1 : 0;
  let top = Infinity;
  for (const corner of corners) {
    if (corner[down] === null) return 0;
    const [, y] = page.convertToViewportPoint(corner[0] ?? 0, corner[1] ?? 0) as number[];
    top = Math.min(top, y);
  }
  return page.height > 0 ? Math.min(1, Math.max(0, top / page.height)) : 0;
}

/** The named actions that a link can run: those that go to another page. */
const NAMED_ACTIONS = ['NextPage', 'PrevPage', 'FirstPage', 'LastPage'] as const;

export type NamedAction = (typeof NAMED_ACTIONS)[number];

function isNamedAction(action: unknown): action is NamedAction {
  return (NAMED_ACTIONS as readonly unknown[]).includes(action);
}

/**
 * The index of the page that the named action `action` of a link on the page `index` goes
 * to, in a file of `count` pages; `null` when there is none (the page after the last, the
 * page before the first).
 */
export function namedPage(action: NamedAction, index: number, count: number): number | null {
  switch (action) {
    case 'NextPage':
      return index + 1 < count ? index + 1 : null;
    case 'PrevPage':
      return index > 0 ? index - 1 : null;
    case 'FirstPage':
      return count > 0 ? 0 : null;
    case 'LastPage':
      return count > 0 ? count - 1 : null;
  }
}

/** What a link does: open an address, go to a destination of the file (by its name, or explicit), or run a named action. */
export type Link = { address: string } | { destination: string | readonly unknown[] } | { action: NamedAction };

/** A link that the view follows: to a destination of the file, or by a named action. */
export type InnerLink = Exclude<Link, { address: string }>;

/** The fields of an annotation, as pdf.js gives them (`getAnnotations`), that a link reads. */
export interface Annotation {
  annotationType: number;
  rect: number[];
  url?: unknown;
  action?: unknown;
  dest?: unknown;
}

/**
 * What the link annotation `annotation` does, `null` when it becomes no link: its address
 * (`linkAddress`), else its named action when it is one that goes to another page, else its
 * destination. A link of another kind (another action, a file, a script) becomes no link.
 */
function linkOf(annotation: Annotation): Link | null {
  if (annotation.url != null) {
    const address = linkAddress(annotation.url);
    return address === null ? null : { address };
  }
  if (annotation.action != null) return isNamedAction(annotation.action) ? { action: annotation.action } : null;
  const destination = annotation.dest;
  if (typeof destination === 'string' || Array.isArray(destination)) return { destination };
  return null;
}

/**
 * The layer of the links of a page: the annotations among `annotations` of the type
 * `linkType` (pdf.js's `AnnotationType.LINK`) that become links, placed on the page `page`
 * as shown. A link to an address opens it in a new tab, the address as its title; a click
 * on another link calls `follow`, and its name says that it goes to a place of the document.
 */
export function linkLayer(
  annotations: readonly Annotation[],
  linkType: number,
  page: PageFrame,
  follow: (link: InnerLink) => void,
): HTMLDivElement {
  const layer = document.createElement('div');
  layer.className = 'flm-pdf-links';
  for (const annotation of annotations) {
    if (annotation.annotationType !== linkType) continue;
    const link = linkOf(annotation);
    if (link === null) continue;
    const element = document.createElement('a');
    const box = percentBox(annotation.rect, page);
    element.style.left = `${box.left}%`;
    element.style.top = `${box.top}%`;
    element.style.width = `${box.width}%`;
    element.style.height = `${box.height}%`;
    if ('address' in link) {
      element.href = link.address;
      element.target = '_blank';
      element.rel = 'noopener';
      element.title = link.address;
    } else {
      // An address, so that the link can take the focus and is announced as one, with its
      // name; the click is the view's.
      element.href = '#';
      element.setAttribute('aria-label', 'Go to a place in the document');
      element.addEventListener('click', (event) => {
        event.preventDefault();
        follow(link);
      });
      // The middle button would open the tools page again in a new tab.
      element.addEventListener('auxclick', (event) => event.preventDefault());
    }
    layer.append(element);
  }
  return layer;
}

/** The reference to a page that an explicit destination begins with. */
type PageReference = Parameters<PDFDocumentProxy['getPageIndex']>[0];

/** An explicit destination, and the index of the page it lies on. */
export interface Target {
  index: number;
  destination: readonly unknown[];
}

/**
 * The page of the file `file` that the destination `destination` lies on, and the explicit
 * destination: a destination given by its name is looked up in the file. `null` when the
 * file has no destination of that name, or when the destination names no page of the file.
 * Rejects when pdf.js fails to read the file.
 */
export async function destinationOf(file: PDFDocumentProxy, destination: string | readonly unknown[]): Promise<Target | null> {
  const explicit: readonly unknown[] | null = typeof destination === 'string' ? await file.getDestination(destination) : destination;
  if (explicit === null || explicit.length === 0) return null;
  const reference = explicit[0];
  let index: number;
  if (typeof reference === 'number') index = reference;
  else if (typeof reference === 'object' && reference !== null) index = await file.getPageIndex(reference as PageReference);
  else return null;
  return Number.isInteger(index) && index >= 0 && index < file.numPages ? { index, destination: explicit } : null;
}
