// The hand-written part of `flm:stdlib/backends/pieces`, spliced into the
// generated stub `api/stdlib/backends/pieces.js` by `tests/api_surface.rs`:
// the constructor of `PieceCommand`, which records the command's object
// under the command's name and lends it before calling `PieceCommand::new`.
import { record_shows, lend_shows } from "flm:_runtime";

// @hand method PieceCommand.constructor
  // `new PieceCommand(element, command, args, shows)`: `shows` is a plain
  // object `{ shows(record, registry, piece_use) }`, recorded under
  // `command` so that the engine instance of the thread that makes the
  // document finds it again.
  constructor(element, command, args, shows) {
    record_shows(command, shows);
    return call(MODULE, "PieceCommand::new", [element, command, args, lend_shows(command)]);
  }
