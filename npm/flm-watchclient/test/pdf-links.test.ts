// The links of the PDF view: the place of a destination in its page, the box of a link in
// its page, and the addresses that become links.

import { test } from 'node:test';
import assert from 'node:assert/strict';
import type { PageFrame } from '../src/tools/views/pdf-links';
import { destinationFraction, linkAddress, percentBox } from '../src/tools/views/pdf-links';

function near(actual: number, expected: number): void {
  assert.ok(Math.abs(actual - expected) < 1e-9, `${actual} is not ${expected}`);
}

/**
 * A page of the view box `viewBox` turned by `rotation` degrees, at the scale 1: the
 * conversion of pdf.js's viewport (`PageViewport`), which flips the y axis and turns the page
 * about its center.
 */
function pageFrame(viewBox: [number, number, number, number], rotation: 0 | 90 | 180 | 270): PageFrame {
  const [x0, y0, x1, y1] = viewBox;
  const centerX = (x0 + x1) / 2;
  const centerY = (y0 + y1) / 2;
  const [a, b, c, d] = { 0: [1, 0, 0, -1], 90: [0, 1, 1, 0], 180: [-1, 0, 0, 1], 270: [0, -1, -1, 0] }[rotation];
  const quarter = a === 0;
  const offsetX = quarter ? Math.abs(centerY - y0) : Math.abs(centerX - x0);
  const offsetY = quarter ? Math.abs(centerX - x0) : Math.abs(centerY - y0);
  const e = offsetX - a * centerX - c * centerY;
  const f = offsetY - b * centerX - d * centerY;
  return {
    width: quarter ? y1 - y0 : x1 - x0,
    height: quarter ? x1 - x0 : y1 - y0,
    rotation,
    convertToViewportPoint: (x: number, y: number) => [a * x + c * y + e, b * x + d * y + f],
  };
}

/** A page of 600 by 800 PDF units, upright. */
const UPRIGHT = pageFrame([0, 0, 600, 800], 0);

/** An explicit destination of the type `type` with the arguments `args`, on a page given by its reference. */
function destination(type: string, ...args: (number | null)[]): unknown[] {
  return [{ num: 12, gen: 0 }, { name: type }, ...args];
}

test('a destination lies at its top, as a fraction of the page height', () => {
  // XYZ: the point's top; its left and its zoom change nothing.
  near(destinationFraction(destination('XYZ', 72, 600, 0), UPRIGHT), 0.25);
  near(destinationFraction(destination('XYZ', null, 600, null), UPRIGHT), 0.25);
  // FitH and FitBH: their top.
  near(destinationFraction(destination('FitH', 400), UPRIGHT), 0.5);
  near(destinationFraction(destination('FitBH', 200), UPRIGHT), 0.75);
  // FitR: the top of its rectangle (left, bottom, right, top).
  near(destinationFraction(destination('FitR', 100, 200, 300, 600), UPRIGHT), 0.25);
  // Fit, FitB, and FitV on an upright page: the page's top.
  assert.equal(destinationFraction(destination('Fit'), UPRIGHT), 0);
  assert.equal(destinationFraction(destination('FitB'), UPRIGHT), 0);
  assert.equal(destinationFraction(destination('FitV', 300), UPRIGHT), 0);
  // A type that is not one of a destination, or none: the page's top.
  assert.equal(destinationFraction(destination('Fitted', 400), UPRIGHT), 0);
  assert.equal(destinationFraction([{ num: 12, gen: 0 }], UPRIGHT), 0);
});

test('a destination that leaves out its top lies at the page top; one beyond the page at its edge', () => {
  assert.equal(destinationFraction(destination('XYZ', 72, null, 2), UPRIGHT), 0);
  assert.equal(destinationFraction(destination('FitH', null), UPRIGHT), 0);
  assert.equal(destinationFraction(destination('FitH'), UPRIGHT), 0);
  // Above the page, below it.
  assert.equal(destinationFraction(destination('FitH', 900), UPRIGHT), 0);
  assert.equal(destinationFraction(destination('FitH', -50), UPRIGHT), 1);
  // A page whose view box does not begin at 0: its top is the top of the view box.
  const shifted = pageFrame([0, 100, 600, 900], 0);
  assert.equal(destinationFraction(destination('FitH', 900), shifted), 0);
  near(destinationFraction(destination('FitH', 500), shifted), 0.5);
});

test('on a turned page, the coordinate that runs down the page as shown gives the place', () => {
  // A quarter turn clockwise: the page's left edge is at the top, and x runs down.
  const quarter = pageFrame([0, 0, 600, 800], 90);
  near(destinationFraction(destination('XYZ', 150, 600, null), quarter), 0.25);
  near(destinationFraction(destination('FitV', 300), quarter), 0.5);
  near(destinationFraction(destination('FitR', 150, 200, 450, 600), quarter), 0.25);
  // A destination that gives only a top gives no place down this page.
  assert.equal(destinationFraction(destination('FitH', 400), quarter), 0);
  // Upside down, the page's bottom is at the top.
  near(destinationFraction(destination('XYZ', 72, 600, null), pageFrame([0, 0, 600, 800], 180)), 0.75);
  // Three quarter turns: the page's right edge is at the top.
  near(destinationFraction(destination('XYZ', 150, 600, null), pageFrame([0, 0, 600, 800], 270)), 0.75);
});

test('a link box is in percent of the page shown, whatever the order of its corners', () => {
  const box = percentBox([60, 600, 180, 640], UPRIGHT);
  near(box.left, 10);
  near(box.top, 20);
  near(box.width, 20);
  near(box.height, 5);
  assert.deepEqual(percentBox([180, 640, 60, 600], UPRIGHT), box);
  // A quarter turn: the page shown is 800 wide and 600 high, x running down and y across.
  const turned = percentBox([60, 600, 180, 640], pageFrame([0, 0, 600, 800], 90));
  near(turned.left, 75);
  near(turned.top, 10);
  near(turned.width, 5);
  near(turned.height, 20);
});

test('only absolute http, https and mailto addresses become links', () => {
  assert.equal(linkAddress('https://example.org/a?b=1#c'), 'https://example.org/a?b=1#c');
  assert.equal(linkAddress('http://example.org'), 'http://example.org/');
  assert.equal(linkAddress('HTTPS://EXAMPLE.ORG/A'), 'https://example.org/A');
  assert.equal(linkAddress('mailto:someone@example.org'), 'mailto:someone@example.org');
  for (const url of ['javascript:alert(1)', 'file:///etc/hosts', 'ftp://example.org/', 'tel:+15550100', 'data:text/html,x', 'appendix.pdf', '/a', '', null, 3]) {
    assert.equal(linkAddress(url), null, String(url));
  }
});
