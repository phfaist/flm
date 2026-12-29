// The levels of the zoom of the output views, shared by the HTML output, the text view and
// the PDF view, and the pure parts of the commands that change a level: a step through the
// levels, the bounds of the wheel and of a pinch, and the steps of the wheel turned over the
// status bar's label; and the storing of a level in the viewer settings, some time after its
// last change. A level is a number, 1 for 100%; it is a whole percent only where it is shown
// and where it is stored.

import { zoomPercent } from '../../shared/viewer';
import type { ZoomAction } from '../../shared/zoom';

/** The levels that the zoom steps through, from 25% to 500%. */
export const ZOOMS = [0.25, 0.33, 0.5, 0.67, 0.75, 0.9, 1, 1.1, 1.25, 1.5, 1.75, 2, 2.5, 3, 4, 5];

/** The next level of `ZOOMS` above `zoom`, or below it when `direction` is -1; `zoom` at the end. */
export function steppedZoom(zoom: number, direction: 1 | -1): number {
  const next = direction > 0 ? ZOOMS.find((step) => step > zoom + 1e-9) : [...ZOOMS].reverse().find((step) => step < zoom - 1e-9);
  return next ?? zoom;
}

/** `zoom` within the bounds of `ZOOMS`, for a level that the wheel or a pinch changes freely. */
export function boundedZoom(zoom: number): number {
  return Math.min(ZOOMS[ZOOMS.length - 1], Math.max(ZOOMS[0], zoom));
}

/** The level after the command `action` on the level `zoom`, `reset` being the default level. */
export function zoomAfter(zoom: number, action: ZoomAction, reset: number): number {
  switch (action) {
    case 'in':
      return steppedZoom(zoom, 1);
    case 'out':
      return steppedZoom(zoom, -1);
    case 'reset':
      return reset;
  }
}

/** The level `zoom` as it is shown: a whole percent (`zoomPercent`), as `120%`. */
export function percent(zoom: number): string {
  return `${zoomPercent(zoom)}%`;
}

/** The pixels of a line of wheel delta (`WheelEvent.DOM_DELTA_LINE`). */
const WHEEL_LINE_PIXELS = 16;

/**
 * The wheel's vertical delta in pixels, given its unit (`WheelEvent.deltaMode`: pixels,
 * lines or pages) and the height of a page of the view.
 */
export function wheelPixels(delta: number, mode: number, pageHeight: number): number {
  if (mode === 1) return delta * WHEEL_LINE_PIXELS;
  if (mode === 2) return delta * pageHeight;
  return delta;
}

/**
 * The pixels of wheel delta that make one step of the level over the status bar's label:
 * less than a notch of a mouse's wheel (100 pixels in most browsers, three lines in others),
 * so that a notch makes one step.
 */
const WHEEL_STEP_PIXELS = 40;

/** The fields of a wheel event that tell its steps. */
export type StepWheel = Pick<WheelEvent, 'deltaY' | 'deltaMode'>;

/**
 * The step of the level that the wheel event `wheel` makes over the status bar's label,
 * given the delta `rest` that the earlier events left and the height of a page of the view:
 * the step (1 in, -1 out, 0 none) and the delta left for the next event. The deltas add up,
 * and make a step once they reach `WHEEL_STEP_PIXELS`; one event makes at most one step, and
 * a step leaves no delta. Turned away from the reader, the wheel zooms in, as over the PDF
 * view.
 */
export function wheelSteps(rest: number, wheel: StepWheel, pageHeight: number): { step: 1 | 0 | -1; rest: number } {
  const total = rest + wheelPixels(wheel.deltaY, wheel.deltaMode, pageHeight);
  if (Math.abs(total) < WHEEL_STEP_PIXELS) return { step: 0, rest: total };
  return { step: total < 0 ? 1 : -1, rest: 0 };
}

/** The time after the last change of a level at which it is stored in the viewer settings, in milliseconds. */
const STORE_DELAY_MS = 300;

/**
 * The storing of a level of the zoom in the viewer settings. `send` stores a value and
 * settles once the server answered, or at once when it sends no request. A change is sent
 * `delay` milliseconds after the last change, one request at a time: the last value changed
 * while a request is under way is sent once that request has settled. The level shown changes
 * at once, by the caller.
 */
export class DelayedStore<T> {
  private readonly send: (value: T) => Promise<unknown>;
  private readonly delay: number;
  /** The value changed and not yet sent, if any. */
  private waiting: { value: T } | null = null;
  /** The timer that sends the value waiting; `null` when none runs. */
  private timer: ReturnType<typeof setTimeout> | null = null;
  /** Whether a request is under way. */
  private sending = false;

  constructor(send: (value: T) => Promise<unknown>, delay = STORE_DELAY_MS) {
    this.send = send;
    this.delay = delay;
  }

  /**
   * Whether a value changed waits to be sent, or a request is under way: meanwhile, the level
   * that a `viewer` message gives does not replace the level shown, which is newer.
   */
  get busy(): boolean {
    return this.waiting !== null || this.sending;
  }

  /** Takes `value` as the value to store, `delay` milliseconds after this change unless another follows. */
  change(value: T): void {
    this.waiting = { value };
    if (this.timer !== null) clearTimeout(this.timer);
    this.timer = setTimeout(this.due, this.delay);
  }

  private readonly due = (): void => {
    this.timer = null;
    this.flush();
  };

  /** Sends the value waiting, once its time has come and no request is under way. */
  private flush(): void {
    if (this.waiting === null || this.timer !== null || this.sending) return;
    const { value } = this.waiting;
    this.waiting = null;
    this.sending = true;
    const settled = (): void => {
      this.sending = false;
      this.flush();
    };
    this.send(value).then(settled, settled);
  }
}
