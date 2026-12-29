// The tools page's side of the messages with the page script, inside the document's page
// that the frame shows. Once the frame has loaded a page, the tools page sends it
// `attach`, with the level of the zoom, and the page script answers `loaded`; the page
// script sends its messages only after `attach`. A message is accepted only from the
// frame's window and from the tools page's own origin, the server's. The tools page also
// prints the page, from the frame's window itself (`print`).

import type { ToPage, ToTools } from '../../shared/messages';
import { envelope, isFrom, readToTools } from '../../shared/messages';

/** The channel to the page script of the page in `frame`. */
export interface Channel {
  /** Sends `message` to the page script. */
  send(message: ToPage): void;
  /** Prints the page, whole, as its own window prints it. */
  print(): void;
  /** Stops listening. */
  close(): void;
}

/** The channel to the page shown in the output view's frame, while there is one. */
let current: Channel | null = null;

/** Sends `message` to the page script of the page the frame shows; nothing without a frame. */
export function toPage(message: ToPage): void {
  current?.send(message);
}

/** Prints the page the frame shows, whole; nothing without a frame. */
export function printPage(): void {
  current?.print();
}

/** The fields of `attach`, which the tools page gives as they are when the frame has loaded a page. */
export type Attachment = Omit<Extract<ToPage, { type: 'attach' }>, 'type'>;

/**
 * Opens the channel to the page in `frame`, which `toPage` sends to until it is closed;
 * `attachment` gives the fields of each `attach`, and `handle` receives each message
 * accepted.
 */
export function connect(frame: HTMLIFrameElement, attachment: () => Attachment, handle: (message: ToTools) => void): Channel {
  const origin = window.location.origin;
  const send = (message: ToPage): void => {
    frame.contentWindow?.postMessage(envelope(message), origin);
  };
  const attach = (): void => send({ type: 'attach', ...attachment() });
  const receive = (event: MessageEvent): void => {
    if (!isFrom(event, frame.contentWindow, origin)) return;
    const message = readToTools(event.data);
    if (message !== null) handle(message);
  };
  frame.addEventListener('load', attach);
  window.addEventListener('message', receive);
  const channel: Channel = {
    send,
    print() {
      try {
        frame.contentWindow?.print();
      } catch {
        // The frame shows a page of another origin, which only its own window prints.
      }
    },
    close() {
      frame.removeEventListener('load', attach);
      window.removeEventListener('message', receive);
      if (current === channel) current = null;
    },
  };
  current = channel;
  return channel;
}
