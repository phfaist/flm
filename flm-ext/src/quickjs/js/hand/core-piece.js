// The hand-written part of `flm:core/piece`, spliced into the generated
// stub `api/core/piece.js` by `tests/api_surface.rs`: the constructor of
// `PieceDecl`, which records the object that builds the piece's node under
// the piece's name and lends it before calling `PieceDecl::tree`.
import { record_piece_node, lend_piece_node } from "flm:_runtime";

// @hand method PieceDecl.tree
  // `new PieceDecl(name, element, place, node, docs)`, the class's one
  // constructor, which mirrors `PieceDecl::tree`: `node` is a plain object
  // `{ build(registry) }`, recorded under `name` so that the engine instance
  // of the thread that makes the document finds it again.
  constructor(name, element, place, node, docs) {
    record_piece_node(name, node);
    return call(MODULE, "PieceDecl::tree", [name, element, place, lend_piece_node(name), docs]);
  }
