// The hand-written part of `flm:techy/node`, spliced into the generated stub
// `api/techy/node.js` by `tests/api_surface.rs`: the class `Nodes`, a sequence
// that an extension can also build and extend, as the `Nodes` of the guest
// client (`src/guest/hand/joined.rs`). The import line here is copied into the
// stub.
import { FlmError } from "flm:_runtime";

// @hand export Nodes
// A sequence that the host answered holds its token. A sequence that the
// extension built or extended holds its parts, `_parts`, in order: each is a
// `Node`, or a sequence that the host answered, which stays one object whatever
// its length. Building, extending, `len()` and `is_empty()` make no call into
// Rust; `get(i)` and the iteration make one only for the nodes of a sequence that
// the host answered.
export class Nodes extends Sequence {
  static from(items) {
    const nodes = new Nodes();
    nodes._parts = [];
    for (const item of items) {
      if (item instanceof Nodes) nodes.push_all(item);
      else if (item instanceof Node) nodes.push(item);
      else throw invalid(item, "a node or a sequence of nodes");
    }
    return nodes;
  }
  push(item) {
    if (!(item instanceof Node)) throw invalid(item, "a node");
    this._parts = this._joined();
    this._parts.push(item);
  }
  push_all(other) {
    if (!(other instanceof Nodes)) throw invalid(other, "a sequence of nodes");
    // The copy keeps `nodes.push_all(nodes)` finite.
    const added = [...other._joined()];
    this._parts = this._joined();
    for (const part of added) this._parts.push(part);
  }
  len() { return this._parts?.reduce((len, part) => len + (part instanceof Nodes ? part.len() : 1), 0) ?? super.len(); }
  is_empty() { return this.len() === 0; }
  get(i) {
    if (this._parts === undefined) return call(this, "get", [i]);
    if (!Number.isInteger(i) || i < 0) throw invalid(i, "a whole number from 0 up", "index");
    let at = i;
    for (const part of this._parts) {
      const len = part instanceof Nodes ? part.len() : 1;
      if (at < len) return part instanceof Nodes ? part.get(at) : part;
      at -= len;
    }
    return null;
  }
  *[Symbol.iterator]() {
    if (this._parts === undefined) return yield* super[Symbol.iterator]();
    for (const part of this._parts) {
      if (part instanceof Nodes) yield* part;
      else yield part;
    }
  }
  // Its parts, in order: those it holds, or the sequence that the host answered.
  _joined() { return this._parts ?? [new Nodes(this._token)]; }
  // The handle of the sequence that the host answered, or `{"@content": [part, …]}`.
  toJSON() {
    if (this._parts === undefined) return super.toJSON();
    const [first, ...others] = this._parts;
    return first instanceof Nodes && others.length === 0 ? first.toJSON() : { "@content": [...this._parts] };
  }
}
register_class("nodes", Nodes);

// The error for `value`, which an extension gives a `Nodes` as an item to add, or as what
// `role` names, where `expected` is taken.
function invalid(value, expected, role = "item") {
  const found = value !== null && typeof value === "object" ? value.constructor?.name ?? "object" : String(value);
  return new FlmError({ kind: "argument", detail: `Invalid ${role} ‘${found}’ in a sequence of nodes (expected: ${expected})` });
}
