// The zoom of the PDF view changed by the wheel and by a pinch reported as wheel events,
// within its bounds, the scroll offsets that keep the point under the pointer in place
// while the zoom changes, and the pixels of a page's canvas.

import { test } from 'node:test';
import assert from 'node:assert/strict';
import type { Box } from '../src/shared/zoom';
import { placeIn, scrollKeeping } from '../src/shared/zoom';
import { ZOOMS, boundedZoom, steppedZoom } from '../src/tools/state/zoom';
import type { Wheel, WheelContext } from '../src/tools/views/pdf-pages';
import { canvasRatio, wheelFactor } from '../src/tools/views/pdf-pages';

function near(actual: number, expected: number): void {
  assert.ok(Math.abs(actual - expected) < 1e-9, `${actual} is not ${expected}`);
}

/** No key held, no pinch under way. */
const NOTHING: WheelContext = { ctrlHeld: false, pinching: false };

/** The Ctrl key held. */
const CTRL: WheelContext = { ctrlHeld: true, pinching: false };

/** A wheel event of `deltaY` pixels, with the fields given. */
function wheel(deltaY: number, fields: Partial<Wheel> = {}): Wheel {
  return { deltaX: 0, deltaY, deltaMode: 0, ctrlKey: false, metaKey: false, ...fields };
}

/** The zoom after the wheel turned by `pixels` from `zoom` with Ctrl held. */
function wheelZoom(zoom: number, pixels: number): number {
  const factor = wheelFactor(wheel(pixels, { ctrlKey: true }), CTRL, 800);
  assert.notEqual(factor, null);
  return boundedZoom(zoom * (factor ?? 1));
}

test('a pinch reported as a wheel follows the fingers, a wheel with Ctrl or Cmd is gentler', () => {
  // Ctrl set while no Ctrl key is held, pixel deltas, no sideways delta: a pinch.
  near(wheelFactor(wheel(-10, { ctrlKey: true }), NOTHING, 800) ?? 0, Math.exp(10 / 100));
  near(wheelFactor(wheel(25, { ctrlKey: true }), NOTHING, 800) ?? 0, Math.exp(-25 / 100));
  // The Ctrl key held: a wheel.
  near(wheelFactor(wheel(-10, { ctrlKey: true }), CTRL, 800) ?? 0, Math.exp(10 / 300));
  // Cmd always means a wheel, with Ctrl set or not.
  near(wheelFactor(wheel(-10, { metaKey: true }), NOTHING, 800) ?? 0, Math.exp(10 / 300));
  near(wheelFactor(wheel(-10, { ctrlKey: true, metaKey: true }), NOTHING, 800) ?? 0, Math.exp(10 / 300));
  // A sideways delta, or deltas in lines, are a wheel's.
  near(wheelFactor(wheel(-10, { ctrlKey: true, deltaX: 2 }), NOTHING, 800) ?? 0, Math.exp(10 / 300));
  near(wheelFactor(wheel(-3, { ctrlKey: true, deltaMode: 1 }), NOTHING, 800) ?? 0, Math.exp(48 / 300));
  // Neither Ctrl nor Cmd: the wheel scrolls.
  assert.equal(wheelFactor(wheel(-10), NOTHING, 800), null);
  assert.equal(wheelFactor(wheel(-10), CTRL, 800), null);
});

test('a wheel event with Ctrl changes nothing while a pinch reported as gesture events is under way', () => {
  const pinching: WheelContext = { ctrlHeld: false, pinching: true };
  assert.equal(wheelFactor(wheel(-10, { ctrlKey: true }), pinching, 800), 1);
  assert.equal(wheelFactor(wheel(40, { ctrlKey: true }), { ctrlHeld: true, pinching: true }, 800), 1);
  assert.equal(wheelFactor(wheel(-10), pinching, 800), null);
});

test('the wheel turned toward the reader zooms out, away from the reader zooms in', () => {
  assert.ok(wheelZoom(1, 100) < 1);
  assert.ok(wheelZoom(1, -100) > 1);
  assert.equal(wheelZoom(1, 0), 1);
  // A notch of a mouse's wheel changes the zoom by about a step of the buttons.
  near(wheelZoom(1, -100), Math.exp(1 / 3));
});

test('opposite deltas of the wheel cancel', () => {
  near(wheelZoom(wheelZoom(1.25, 120), -120), 1.25);
  near(wheelZoom(wheelZoom(0.8, -37.5), 37.5), 0.8);
  // Many small deltas, as a pinch of a trackpad gives, add up as one.
  let zoom = 1;
  for (let i = 0; i < 20; i += 1) zoom = wheelZoom(zoom, -5);
  near(zoom, wheelZoom(1, -100));
});

test('the wheel keeps the zoom within the levels, from 25% to 500%', () => {
  assert.equal(wheelZoom(1, 10000), 0.25);
  assert.equal(wheelZoom(1, -10000), 5);
  assert.equal(wheelZoom(ZOOMS[ZOOMS.length - 1], -100), 5);
  assert.equal(wheelZoom(ZOOMS[0], 100), 0.25);
  assert.equal(boundedZoom(0.4), 0.4);
  assert.equal(boundedZoom(6), 5);
});

test('the buttons step from the zoom the wheel left', () => {
  const zoom = wheelZoom(1, -40);
  assert.ok(zoom > 1.1 && zoom < 1.25);
  assert.equal(steppedZoom(zoom, 1), 1.25);
  assert.equal(steppedZoom(zoom, -1), 1.1);
});

test('the scroll offsets keep the point under the pointer on the same place of the page', () => {
  const point = { x: 300, y: 200 };
  const scroll = { x: 50, y: 900 };
  // The second page at the zoom 1, below the first and a gap; then at the zoom 2, where the
  // margin and the gap keep their size.
  const before: Box = { left: 24, top: 24 + 1056 + 16, width: 816, height: 1056 };
  const after: Box = { left: 24, top: 24 + 2112 + 16, width: 1632, height: 2112 };
  const place = placeIn(before, scroll, point);
  near(place.x, (50 + 300 - 24) / 816);
  near(place.y, (900 + 200 - 1096) / 1056);
  // The same box gives the same offsets back.
  const same = scrollKeeping(before, place, point);
  near(same.x, scroll.x);
  near(same.y, scroll.y);
  // At the zoom 2, the point of the visible part lies on the same place of the page.
  const kept = scrollKeeping(after, place, point);
  near(kept.x, 24 + 2 * (50 + 300 - 24) - 300);
  near(kept.y, 2152 + 2 * (900 + 200 - 1096) - 200);
  const again = placeIn(after, kept, point);
  near(again.x, place.x);
  near(again.y, place.y);
});

test('a page\'s canvas holds at most 2^25 pixels, and at most 32767 on a side', () => {
  // A letter page at 100% and at 500%, in CSS pixels.
  const [width, height] = [816, 1056];
  assert.equal(canvasRatio(width, height, 2), 2);
  assert.equal(canvasRatio(width * 5, height * 5, 1), 1);
  const ratio = canvasRatio(width * 5, height * 5, 2);
  const pixels = Math.floor(width * 5 * ratio) * Math.floor(height * 5 * ratio);
  assert.ok(ratio < 2);
  assert.ok(pixels <= 2 ** 25 && pixels > 0.999 * 2 ** 25, `${pixels} pixels`);
  // A long, narrow page: its height is the bound.
  near(canvasRatio(100, 40000, 2) * 40000, 32767);
});
