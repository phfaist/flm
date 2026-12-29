// The clicks on the page's links, and the page's part of Back and Forward in the HTML view
// (`PROTOCOL.md`, "Back and Forward"), once the tools page has sent `attach`. The page script
// follows a click on a link within the page itself (`followedId`): it keeps the browser from
// following the link, so that neither the page's address nor the browser's history changes,
// scrolls the element that the link names into view at once, and tells the tools page the
// place it left and the place it went to. It opens a link that would load another page in the
// frame (`leavesPage`) in a new tab, so that the frame keeps the page. A click that the page's
// own handlers or Inspect took, a click with a modifier, and any other link are left to the
// browser. The tools page keeps the history, and sends the place to scroll to at each step of
// it (`scrollToPlace`).
//
// The keys of the history pressed in the page, outside a field of text, go to the tools page
// while the page script takes the tools page's keys (`takesKeys`); the mouse's back and
// forward buttons go to it in a program's window too, as the tools page takes them there.

import { historyButton, historyKey, takesText } from '../shared/history';
import type { Anchor, PagePlace } from '../shared/page-links';
import { followedId, leavesPage, lineOf, placeAt, plainClick } from '../shared/page-links';
import { scrollsWithPage } from './scrolling';
import { attached, post, takesKeys } from './tools';

/**
 * The elements of the page that have an `id`, are laid out and move with the page as it
 * scrolls, with their tops in the page, in the order of the page; and the page's end, the
 * bottom of its root element. In CSS pixels of the window, at any level of the zoom.
 */
function pageAnchors(): { anchors: Anchor[]; end: number } {
  const known = new Map<Element, boolean>();
  const anchors: Anchor[] = [];
  for (const element of Array.from(document.querySelectorAll('[id]'))) {
    if (element.id === '') continue;
    const rect = element.getBoundingClientRect();
    // An element that is not shown has an empty rectangle.
    if ((rect.width === 0 && rect.height === 0) || !scrollsWithPage(element, known)) continue;
    anchors.push({ id: element.id, top: rect.top + window.scrollY });
  }
  return { anchors, end: document.documentElement.getBoundingClientRect().bottom + window.scrollY };
}

/** The place of the window's top in the page. */
function placeShown(): PagePlace {
  const { anchors, end } = pageAnchors();
  return placeAt(anchors, window.scrollY, end);
}

/**
 * Scrolls the window at once (also on a page whose style asks for smooth scrolling) so that
 * its top is at the place `place`; nothing when the page has no element with the place's `id`.
 */
export function scrollToPlace(place: PagePlace): void {
  const { anchors, end } = pageAnchors();
  const line = lineOf(place, anchors, end);
  if (line !== null) window.scrollTo({ top: line, behavior: 'instant' });
}

/** The link of the page's HTML that `target`, the target of a click, is in, or `null`. */
function linkAround(target: EventTarget | null): HTMLAnchorElement | null {
  const element = target instanceof Element ? target : target instanceof Node ? target.parentElement : null;
  const link = element?.closest('a[href]');
  return link instanceof HTMLAnchorElement ? link : null;
}

/**
 * Follows the clicks on the links within the page, and opens the links to other pages in a
 * new tab, once the tools page has sent `attach`.
 * The page script listens after the page's own handlers, which can take a click first.
 */
export function startLinks(): void {
  window.addEventListener('click', (event) => {
    // Inspect takes its clicks before the page's own handlers, and prevents their action.
    if (!attached() || event.defaultPrevented || !plainClick(event)) return;
    const link = linkAround(event.target);
    if (link === null) return;
    const fields = { href: link.href, target: link.target, download: link.hasAttribute('download') };
    if (leavesPage(fields, window.location.href)) {
      event.preventDefault();
      window.open(link.href, '_blank', 'noopener');
      return;
    }
    const id = followedId(fields, window.location.href, (each) => document.getElementById(each) !== null);
    const element = id === null ? null : document.getElementById(id);
    if (element === null) return;
    event.preventDefault();
    const from = placeShown();
    element.scrollIntoView({ block: 'start', behavior: 'instant' });
    post({ type: 'link-followed', from, to: placeShown() });
  });
}

/**
 * Sends the keys and the mouse's buttons of the history pressed in the page to the tools
 * page; the browser then takes no step of its own history, where it lets a page prevent it.
 */
export function startHistoryKeys(): void {
  window.addEventListener('keydown', (event) => {
    const step = historyKey(event);
    if (step === null || !takesKeys() || takesText(event.target)) return;
    event.preventDefault();
    post({ type: 'history-asked', step });
  }, true);
  const pressed = (event: MouseEvent): void => {
    const step = historyButton(event.button);
    if (step === null || !attached()) return;
    event.preventDefault();
    if (event.type === 'mouseup') post({ type: 'history-asked', step });
  };
  window.addEventListener('mousedown', pressed, true);
  window.addEventListener('mouseup', pressed, true);
}
