// The links of the page in the tools page's frame (`PROTOCOL.md`, "Back and Forward"): which
// click on which link the page script takes, to scroll to a place within the page, so that the
// tools page can keep a history of the places left, or to open another page in a new tab; and
// the places of the page, plain values that the window's session storage holds and that the
// page script computes and finds again. Plain values and functions, so that the tests can run
// each case.

import { isObject } from './protocol';

/**
 * A place in the page, as the top of the window: in the span from the top of the element
 * whose `id` is `id` to the top of the next element below it that has an `id` (or to the
 * page's end), the fraction `fraction` of the way down, from 0 to 1. With `id` `null`, the
 * span is from the page's top to the top of the first element that has an `id`. Such a place
 * stays right through a build that leaves the text near it unchanged, and through a change of
 * the zoom, which lays the text out again at the frame's width.
 */
export interface PagePlace {
  id: string | null;
  fraction: number;
}

/** Whether `value` is a place in the page: an `id` that is a text other than `''`, or `null`, and a fraction from 0 to 1. */
export function isPagePlace(value: unknown): value is PagePlace {
  if (!isObject(value)) return false;
  const { id, fraction } = value;
  return (id === null || (typeof id === 'string' && id !== '')) && typeof fraction === 'number' && fraction >= 0
    && fraction <= 1;
}

/** The place in the page that `value` gives, with its fields alone; `null` when it is none. */
export function readPagePlace(value: unknown): PagePlace | null {
  return isPagePlace(value) ? { id: value.id, fraction: value.fraction } : null;
}

/**
 * An element of the page that has an `id`, as the places count from it: the `id`, and the
 * top of the element in the page, in CSS pixels of the window.
 */
export interface Anchor {
  id: string;
  top: number;
}

/** The span of the place whose element is `anchor` (`null` for the page's top), among `anchors`, in a page whose end is at `end`. */
function spanFrom(anchor: Anchor | null, anchors: readonly Anchor[], end: number): { start: number; end: number } {
  const start = anchor?.top ?? 0;
  let next = Infinity;
  for (const each of anchors) {
    if ((anchor === null || each.top > anchor.top) && each.top < next) next = each.top;
  }
  return { start, end: Math.max(start, next === Infinity ? end : next) };
}

/**
 * The place of the line `line` of the page (the top of the window, in CSS pixels of the
 * window), among the elements `anchors`, in the order of the page, of a page whose end is at
 * `end`. The place's element is the one whose top is the nearest at or above the line, the
 * last in the order of the page of those whose tops are the same (the innermost, when one
 * holds the other).
 */
export function placeAt(anchors: readonly Anchor[], line: number, end: number): PagePlace {
  let anchor: Anchor | null = null;
  for (const each of anchors) {
    if (each.top <= line && (anchor === null || each.top >= anchor.top)) anchor = each;
  }
  const span = spanFrom(anchor, anchors, end);
  const length = span.end - span.start;
  const fraction = length > 0 ? Math.min(1, Math.max(0, (line - span.start) / length)) : 0;
  return { id: anchor?.id ?? null, fraction };
}

/**
 * The line of the page at the place `place`, among the elements `anchors`, in the order of
 * the page, of a page whose end is at `end`; `null` when no element of `anchors` has the
 * place's `id`. Of elements with the same `id`, the first counts, as for the page's own
 * links.
 */
export function lineOf(place: PagePlace, anchors: readonly Anchor[], end: number): number | null {
  const anchor = place.id === null ? null : anchors.find((each) => each.id === place.id);
  if (anchor === undefined) return null;
  const span = spanFrom(anchor, anchors, end);
  return span.start + place.fraction * (span.end - span.start);
}

/** The fields of a click that tell whether the page script may take the click on a link. */
export type LinkClick = Pick<MouseEvent, 'button' | 'ctrlKey' | 'metaKey' | 'shiftKey' | 'altKey'>;

/** Whether `click` is one of the main button, without Ctrl, Cmd, Shift or Alt: the others are the browser's (a new tab, a download). */
export function plainClick(click: LinkClick): boolean {
  return click.button === 0 && !click.ctrlKey && !click.metaKey && !click.shiftKey && !click.altKey;
}

/** The fields of a link that tell where it goes: its address, resolved (`href`), its `target`, and whether it has a `download`. */
export interface LinkFields {
  href: string;
  target: string;
  download: boolean;
}

/** Whether the browser would show the link `link` in the page's own window: a `target` of `''` or `_self`, and no `download`. */
function inOwnWindow(link: LinkFields): boolean {
  return (link.target === '' || link.target === '_self') && !link.download;
}

/** Whether the addresses `one` and `other` are the same but for their fragments. */
function samePage(one: URL, other: URL): boolean {
  return one.origin === other.origin && one.pathname === other.pathname && one.search === other.search;
}

/** The address `address`, parsed; `null` when it is not a valid absolute address. */
function parsed(address: string): URL | null {
  try {
    return new URL(address);
  } catch {
    return null;
  }
}

/**
 * The `id` of the element of the page that a click on the link `link` goes to, when the page
 * script follows it within the page; `null` when it does not. The page script follows a link
 * shown in the page's own window (a `target` of `''` or `_self`), without a `download`, whose
 * address is that of the page, `page`, but for its fragment, and whose fragment,
 * percent-decoded as the HTML standard looks it up, names an element of the page (`exists`). A
 * fragment that is not valid percent-encoded UTF-8 names none.
 */
export function followedId(link: LinkFields, page: string, exists: (id: string) => boolean): string | null {
  const to = parsed(link.href);
  const here = parsed(page);
  if (!inOwnWindow(link) || to === null || here === null || !samePage(to, here)) return null;
  const fragment = to.hash.slice(1);
  if (fragment === '') return null;
  let decoded: string;
  try {
    decoded = decodeURIComponent(fragment);
  } catch {
    return null;
  }
  return exists(decoded) ? decoded : null;
}

/**
 * Whether a click on the link `link` would load another page in place of the page whose
 * address is `page`: a link shown in the page's own window (a `target` of `''` or `_self`),
 * without a `download`, whose address has the scheme `http` or `https` and differs from the
 * page's in more than its fragment. The page script opens such a link in a new tab, so that
 * the frame keeps the page.
 */
export function leavesPage(link: LinkFields, page: string): boolean {
  const to = parsed(link.href);
  const here = parsed(page);
  if (!inOwnWindow(link) || to === null || here === null) return false;
  return (to.protocol === 'http:' || to.protocol === 'https:') && !samePage(to, here);
}
