// The parts of the zoom of the output that the tools page and the page script share: the
// keys that change the zoom, and the computation that keeps a place of the content under a
// point of the visible part while the zoom changes.

/** A command on the zoom of the output: one step in, one step out, or back to the default level. */
export type ZoomAction = 'in' | 'out' | 'reset';

/** The fields of a key event that tell whether it is a zoom key. */
export type ZoomKeyEvent = Pick<KeyboardEvent, 'key' | 'ctrlKey' | 'metaKey' | 'altKey'>;

/**
 * The command of the key pressed in `event`, or `null` when it is not a zoom key. The zoom
 * keys are Ctrl or Cmd, without Alt, with `=` or `+` (in), `-` or `_` (out), or `0`
 * (reset). Shift is allowed, so that `+` and `_` count on a keyboard where Shift types them.
 */
export function zoomKey(event: ZoomKeyEvent): ZoomAction | null {
  if (!(event.ctrlKey || event.metaKey) || event.altKey) return null;
  switch (event.key) {
    case '=':
    case '+':
      return 'in';
    case '-':
    case '_':
      return 'out';
    case '0':
      return 'reset';
    default:
      return null;
  }
}

/** A point, or a pair of scroll offsets, in CSS pixels. */
export interface Point {
  x: number;
  y: number;
}

/** The place and size of an element in the scrolled content, in CSS pixels. */
export interface Box {
  left: number;
  top: number;
  width: number;
  height: number;
}

/**
 * Where the point `point` of the visible part (from its top left corner) lies in the
 * element `box`, for the scroll offsets `scroll`: as fractions of the element's width and
 * height.
 */
export function placeIn(box: Box, scroll: Point, point: Point): Point {
  return {
    x: box.width > 0 ? (scroll.x + point.x - box.left) / box.width : 0,
    y: box.height > 0 ? (scroll.y + point.y - box.top) / box.height : 0,
  };
}

/**
 * The scroll offsets that bring the place `place` of the element `box` (fractions of its
 * size, as `placeIn` gives them) under the point `point` of the visible part.
 */
export function scrollKeeping(box: Box, place: Point, point: Point): Point {
  return { x: box.left + place.x * box.width - point.x, y: box.top + place.y * box.height - point.y };
}
