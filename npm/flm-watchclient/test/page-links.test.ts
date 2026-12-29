// The links of the page in the frame: which click on which link the page script takes, to
// scroll within the page or to open another page in a new tab, and the places of the page that
// the history of the HTML view holds.

import { test } from 'node:test';
import assert from 'node:assert/strict';
import type { Anchor, LinkClick, LinkFields, PagePlace } from '../src/shared/page-links';
import { followedId, isPagePlace, leavesPage, lineOf, placeAt, plainClick, readPagePlace } from '../src/shared/page-links';

const PAGE = 'http://127.0.0.1:8000/';

/** The `id`s of the elements of the page that the tests' links can name. */
const IDS = new Set(['sec-intro', 'sec-recap', 'fn-1', 'sec--Équations', '%41']);

/** The `id` of the element that a click on a link to `href` goes to, with the fields given. */
function followed(href: string, fields: Partial<LinkFields> = {}, page = PAGE): string | null {
  return followedId({ href, target: '', download: false, ...fields }, page, (id) => IDS.has(id));
}

test('a link to an element of the same page is followed by the page script', () => {
  assert.equal(followed(`${PAGE}#sec-recap`), 'sec-recap');
  assert.equal(followed(`${PAGE}#fn-1`, { target: '_self' }), 'fn-1');
  // The page's own address may have a fragment too.
  assert.equal(followed(`${PAGE}#sec-intro`, {}, `${PAGE}#sec-recap`), 'sec-intro');
  // A fragment is looked for percent-decoded, as the HTML standard looks for it, not as it is.
  assert.equal(followed(`${PAGE}#sec--%C3%89quations`), 'sec--Équations');
  assert.equal(followed(`${PAGE}#%2541`), '%41');
  assert.equal(followed(`${PAGE}#%41`), null);
});

test('a link to another page, or to no element of the page, is not followed within the page', () => {
  const others = [
    `${PAGE}`,
    `${PAGE}#`,
    `${PAGE}#sec-missing`,
    `${PAGE}#%E0%A4%A`,
    'http://127.0.0.1:8000/exercises.html#sec-recap',
    'http://127.0.0.1:8000/?page=2#sec-recap',
    'http://127.0.0.1:9000/#sec-recap',
    'https://127.0.0.1:8000/#sec-recap',
    'https://example.org/#sec-recap',
    'mailto:someone@example.org',
    'javascript:void(0)',
    'not an address',
  ];
  for (const href of others) assert.equal(followed(href), null, href);
});

test('a link to another window, or that downloads, is not followed within the page', () => {
  assert.equal(followed(`${PAGE}#sec-recap`, { target: '_blank' }), null);
  assert.equal(followed(`${PAGE}#sec-recap`, { target: '_top' }), null);
  assert.equal(followed(`${PAGE}#sec-recap`, { target: 'other' }), null);
  assert.equal(followed(`${PAGE}#sec-recap`, { download: true }), null);
});

/** Whether a click on a link to `href`, with the fields given, would load another page in the frame. */
function leaves(href: string, fields: Partial<LinkFields> = {}, page = PAGE): boolean {
  return leavesPage({ href, target: '', download: false, ...fields }, page);
}

test('a link that would load another page in the frame opens in a new tab', () => {
  const others = [
    'https://example.org/',
    'https://example.org/#sec-recap',
    'http://127.0.0.1:8000/exercises.html',
    'http://127.0.0.1:8000/exercises.html#sec-recap',
    'http://127.0.0.1:8000/?page=2',
    'http://127.0.0.1:9000/',
    'https://127.0.0.1:8000/',
  ];
  for (const href of others) {
    assert.equal(leaves(href), true, href);
    assert.equal(leaves(href, { target: '_self' }), true, href);
    assert.equal(leaves(href, {}, `${PAGE}#sec-intro`), true, href);
  }
});

test('a link to the page itself, or of another scheme, opens no new tab', () => {
  const others = [
    `${PAGE}`,
    `${PAGE}#`,
    `${PAGE}#sec-recap`,
    `${PAGE}#sec-missing`,
    'mailto:someone@example.org',
    'javascript:void(0)',
    'file:///tmp/notes.html',
    'blob:http://127.0.0.1:9000/0b0e',
    'not an address',
  ];
  for (const href of others) assert.equal(leaves(href), false, href);
  assert.equal(leaves(PAGE, {}, `${PAGE}#sec-intro`), false);
});

test('a link to another page with a window of its own, or that downloads, is left to the browser', () => {
  for (const target of ['_blank', '_top', 'other']) assert.equal(leaves('https://example.org/', { target }), false, target);
  assert.equal(leaves('https://example.org/', { download: true }), false);
});

/** A click of the button `button`, with the modifiers given. */
function click(button: number, modifiers: Partial<LinkClick> = {}): LinkClick {
  return { button, ctrlKey: false, metaKey: false, shiftKey: false, altKey: false, ...modifiers };
}

test('only a click of the main button without a modifier is the page script\'s', () => {
  assert.equal(plainClick(click(0)), true);
  for (const button of [1, 2, 3, 4]) assert.equal(plainClick(click(button)), false, String(button));
  for (const modifier of ['ctrlKey', 'metaKey', 'shiftKey', 'altKey'] as const) {
    assert.equal(plainClick(click(0, { [modifier]: true })), false, modifier);
  }
  assert.equal(plainClick(click(0, { ctrlKey: true, shiftKey: true })), false);
});

/** The elements that have an `id` of a page whose end is at 2000: a region around all, and headings. */
const ANCHORS: Anchor[] = [
  { id: 'flm-region-content', top: 100 },
  { id: 'sec-intro', top: 100 },
  { id: 'sec-recap', top: 600 },
  { id: 'fn-1', top: 1500 },
];
const END = 2000;

function near(actual: number | null, expected: number): void {
  assert.ok(actual !== null && Math.abs(actual - expected) < 1e-9, `${actual} is not ${expected}`);
}

test('a place is the element whose top is the nearest above, and how far to the next one', () => {
  assert.deepEqual(placeAt(ANCHORS, 350, END), { id: 'sec-intro', fraction: 0.5 });
  assert.deepEqual(placeAt(ANCHORS, 600, END), { id: 'sec-recap', fraction: 0 });
  assert.deepEqual(placeAt(ANCHORS, 1050, END), { id: 'sec-recap', fraction: 0.5 });
  // After the last element, the span goes to the page's end.
  assert.deepEqual(placeAt(ANCHORS, 1750, END), { id: 'fn-1', fraction: 0.5 });
  // Of two elements with the same top, the later in the page (the inner one).
  assert.equal(placeAt(ANCHORS, 100, END).id, 'sec-intro');
  // The order of the page decides only between the same tops: an element placed out of the order counts by its top.
  assert.deepEqual(placeAt([ANCHORS[2]!, ANCHORS[1]!], 350, END), { id: 'sec-intro', fraction: 0.5 });
});

test('above every element, the place counts from the page\'s top', () => {
  assert.deepEqual(placeAt(ANCHORS, 25, END), { id: null, fraction: 0.25 });
  assert.deepEqual(placeAt([], 500, END), { id: null, fraction: 0.25 });
  near(lineOf({ id: null, fraction: 0.25 }, ANCHORS, END), 25);
  near(lineOf({ id: null, fraction: 0.25 }, [], END), 500);
});

test('the line of a place is found again, in the page as it was laid out or as it is again', () => {
  for (const line of [0, 25, 100, 350, 600, 1049.5, 1500, 1999]) near(lineOf(placeAt(ANCHORS, line, END), ANCHORS, END), line);
  // At twice the zoom, with the text laid out again: the place is at the same fraction of its span.
  const zoomed = ANCHORS.map((anchor) => ({ id: anchor.id, top: anchor.top * 2 + (anchor.id === 'fn-1' ? 40 : 0) }));
  near(lineOf({ id: 'sec-recap', fraction: 0.5 }, zoomed, END * 2 + 40), 1200 + (3040 - 1200) / 2);
  // After a build that changed the page above the place: the place moves with its element.
  const shifted = ANCHORS.map((anchor) => ({ id: anchor.id, top: anchor.id === 'flm-region-content' ? 100 : anchor.top + 300 }));
  near(lineOf({ id: 'sec-recap', fraction: 0.5 }, shifted, END + 300), 1350);
});

test('a place whose element the page no longer has is not found', () => {
  assert.equal(lineOf({ id: 'sec-gone', fraction: 0 }, ANCHORS, END), null);
  assert.equal(lineOf({ id: 'sec-recap', fraction: 0 }, [], END), null);
});

test('a line beyond the page\'s end, or a page with nothing after its last element, keeps the fraction within 0 and 1', () => {
  assert.deepEqual(placeAt(ANCHORS, 2500, END), { id: 'fn-1', fraction: 1 });
  assert.deepEqual(placeAt([{ id: 'last', top: 2000 }], 2000, END), { id: 'last', fraction: 0 });
  near(lineOf({ id: 'last', fraction: 0.5 }, [{ id: 'last', top: 2000 }], END), 2000);
});

test('a place is read from a value, and anything else is left out', () => {
  const places: PagePlace[] = [{ id: 'sec-recap', fraction: 0.5 }, { id: null, fraction: 0 }, { id: 'x', fraction: 1 }];
  for (const place of places) {
    assert.equal(isPagePlace(place), true);
    assert.deepEqual(readPagePlace({ ...place, extra: true }), place);
  }
  const malformed: unknown[] = [
    null, 'sec-recap', 0, [], {}, { id: 'sec-recap' }, { fraction: 0.5 }, { id: '', fraction: 0 },
    { id: 1, fraction: 0 }, { id: 'x', fraction: -0.1 }, { id: 'x', fraction: 1.5 }, { id: 'x', fraction: NaN },
    { id: 'x', fraction: '0.5' }, { id: undefined, fraction: 0 },
  ];
  for (const value of malformed) {
    assert.equal(isPagePlace(value), false, JSON.stringify(value));
    assert.equal(readPagePlace(value), null, JSON.stringify(value));
  }
});
