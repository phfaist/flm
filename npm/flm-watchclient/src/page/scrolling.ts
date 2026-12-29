// Which elements of the page move with it as it scrolls, as the places that the zoom keeps and
// that the history records are counted from them: an element fixed or sticky, or inside one,
// stays in the window instead.

/**
 * Whether `element` moves with the page as it scrolls: neither it nor an element around it is
 * fixed or sticky. `known` keeps the answers found, for the elements around it too, so that
 * a question about many elements of the page reads each element's style once.
 */
export function scrollsWithPage(element: Element, known: Map<Element, boolean> = new Map()): boolean {
  const found = known.get(element);
  if (found !== undefined) return found;
  const position = window.getComputedStyle(element).position;
  const moves = position !== 'fixed' && position !== 'sticky'
    && (element.parentElement === null || scrollsWithPage(element.parentElement, known));
  known.set(element, moves);
  return moves;
}
