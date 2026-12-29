// The hand-written parts of `flm:lang/mint`, spliced into the generated stub
// `api/lang/mint.js` by `tests/api_surface.rs`: the classes of the `flm-core`
// types `ArgDef` and `BodyDef`, the function `arg_def_from_code` (which reads
// its answer back as an `ArgDef`), and the dual class `ElementDef` (a data
// form with fields, or a helper-made form holding a handle).

// @hand export ArgDef
// An argument: `ArgDef.mandatory(name)`, `ArgDef.optional(name)`,
// `arg_def_from_code(code)`, or `new ArgDef(syntax)` and
// `ArgDef.named(name, syntax)`, where `syntax` is an argument code (`"r()"`)
// or a structured syntax, a standard kind written as data (`{ syntax:
// "delimited-group", delimiters: ["(", ")"] }`, a tack-on argument with its
// fields: `{ syntax: "tack-on", fields: [{ name: "label", args:
// [new ArgDef({ syntax: "chars-group" })], repeatable: true }] }`, a key-value
// argument with its keys: `{ syntax: "key-vals", keys: [{ name: "alt", value:
// new ArgDef({ syntax: "key-value" }).movable() }] }`, with `additional_keys:
// true` where a use may write other keys too); Rust's
// `ArgDef::new` takes the standard kind itself, or a parser of a feature's
// own, which data cannot carry. Written as the map `{ code, name, layout,
// opaque_wrapper, movable, docs, mode, scoped, events, role }`, with the keys
// of the structured syntax in place of `code` for an argument declared by
// one.
export class ArgDef {
  constructor(syntax) {
    const code = typeof syntax === "string";
    this.code = code ? syntax : null;
    this.syntax_ = code ? null : syntax;
    this.name = null;
    this.layout_ = ArgLayout.Inline;
    this.opaque_wrapper_ = false;
    this.movable_ = false;
    this.docs_ = "";
    this.mode_ = null;
    this.scoped_ = [];
    this.events_ = [];
    this.role_ = null;
  }
  static named(name, syntax) { const arg = new ArgDef(syntax); arg.name = name; return arg; }
  static mandatory(name) { return ArgDef.named(name, "{"); }
  static optional(name) { return ArgDef.named(name, "["); }
  layout(layout) { this.layout_ = layout; return this; }
  blocks() { return this.layout(ArgLayout.Blocks); }
  // Mirrors `ArgDef::with_opaque_wrapper`: the argument's content is placed
  // under an opaque wrapper, which keeps its text as typed.
  with_opaque_wrapper() { this.opaque_wrapper_ = true; return this; }
  // Mirrors `ArgDef::movable`: the argument's content must be movable
  // content, which holds nothing tied to its place, such as a footnote or a
  // numbered equation; the block-structure pass reports each node of the
  // content that is.
  movable() { this.movable_ = true; return this; }
  docs(text) { this.docs_ = text; return this; }
  // Mirrors `ArgDef::mode`: the argument is parsed in the mode `mode`.
  mode(mode) { this.mode_ = mode; return this; }
  // Mirrors `ArgDef::scoped`: the commands of the scoped package `name` are
  // legal inside the argument.
  scoped(name) { this.scoped_.push(name); return this; }
  // Mirrors `ArgDef::event`: the argument is read under the state event
  // `event` (`FlmEvent.StandardState`), after the events declared before it.
  event(event) { this.events_.push(event); return this; }
  // Mirrors `ArgDef::role`: the argument's role, the registered name of what
  // it holds (`flm.refs.target`).
  role(name) { this.role_ = name; return this; }
  toJSON() {
    const syntax = this.code === null ? this.syntax_ : { code: this.code };
    return { ...syntax, name: this.name, layout: this.layout_, opaque_wrapper: this.opaque_wrapper_, movable: this.movable_, docs: this.docs_, mode: this.mode_, scoped: this.scoped_, events: this.events_, role: this.role_ };
  }
  // The argument the map `data` declares, as Rust writes an argument it
  // answers (`arg_def_from_code`, `refs.label_fields_arg`); the arguments
  // of a tack-on argument's fields and the values of a key-value argument's
  // keys are read the same way.
  static read_(data) {
    const { code, name, layout, opaque_wrapper, movable, docs, mode, scoped, events, role, ...syntax } = data;
    if (syntax.syntax === "tack-on") {
      syntax.fields = syntax.fields.map((field) => ({ ...field, args: field.args.map(ArgDef.read_) }));
    }
    if (syntax.syntax === "key-vals" && syntax.keys) {
      syntax.keys = syntax.keys.map((key) => (key.value ? { ...key, value: ArgDef.read_(key.value) } : key));
    }
    const arg = new ArgDef(code ?? syntax).layout(layout ?? ArgLayout.Inline).docs(docs ?? "");
    arg.name = name ?? null;
    arg.opaque_wrapper_ = opaque_wrapper ?? false;
    arg.movable_ = movable ?? false;
    arg.mode_ = mode ?? null;
    arg.scoped_ = scoped ?? [];
    arg.events_ = events ?? [];
    arg.role_ = role ?? null;
    return arg;
  }
}
// @hand export arg_def_from_code
// The argument the code `code` stands for (`"{"`, `"["`, `"*"`, `"r()"`, …).
export function arg_def_from_code(code) { return ArgDef.read_(call(MODULE, "arg_def_from_code", [code])); }
// @hand export BodyDef
// An environment's body: `new BodyDef()` and the builder methods.
export class BodyDef {
  constructor() { this.layout_ = BodyLayout.FromRole; this.opaque_wrapper_ = false; this.verbatim_ = false; this.mode_ = null; this.scoped_ = []; this.events_ = []; }
  layout(layout) { this.layout_ = layout; return this; }
  blocks() { return this.layout(BodyLayout.Blocks); }
  // Mirrors `BodyDef::with_opaque_wrapper`: the body's content is placed
  // under an opaque wrapper, which keeps its text as typed.
  with_opaque_wrapper() { this.opaque_wrapper_ = true; return this; }
  verbatim() { this.verbatim_ = true; return this; }
  mode(mode) { this.mode_ = mode; return this; }
  // Mirrors `BodyDef::scoped`: the commands of the scoped package `name` are
  // legal inside the body.
  scoped(name) { this.scoped_.push(name); return this; }
  // Mirrors `BodyDef::event`: the body is read under the state event
  // `event` (`FlmEvent.StandardState`), after the events declared before it.
  event(event) { this.events_.push(event); return this; }
  toJSON() { return { layout: this.layout_, opaque_wrapper: this.opaque_wrapper_, verbatim: this.verbatim_, mode: this.mode_, scoped: this.scoped_, events: this.events_ }; }
}
// @hand export ElementDef
// An element declaration: `new ElementDef(owner, names, syntax, element)`
// and the builder methods. A declaration a user definition's helper made
// (`ud.element_def(…)`) holds a token instead of fields: its accessors answer
// `null`, and `docs`/`modes`/`weak`/`holds_template_text` are asked of Rust.
export class ElementDef extends Handle {
  constructor(owner, names, syntax, element) {
    super(null);
    this.owner_ = owner;
    this.names_ = names;
    this.syntax_ = syntax;
    this.element_ = element;
    this.docs_ = "";
    this.modes_ = null;
    this.weak_ = false;
    this.holds_template_text_ = false;
  }
  docs(text) {
    if (this._token !== null) { this._token = call(this, "docs", [text])._token; return this; }
    this.docs_ = text;
    return this;
  }
  modes(list) {
    if (this._token !== null) { this._token = call(this, "modes", [list])._token; return this; }
    this.modes_ = list;
    return this;
  }
  weak() {
    if (this._token !== null) { this._token = call(this, "weak", [])._token; return this; }
    this.weak_ = true;
    return this;
  }
  holds_template_text() {
    if (this._token !== null) { this._token = call(this, "holds_template_text", [])._token; return this; }
    this.holds_template_text_ = true;
    return this;
  }
  owner() { return this._token === null ? this.owner_ : null; }
  names() { return this._token === null ? this.names_ : null; }
  syntax() { return this._token === null ? this.syntax_ : null; }
  element() { return this._token === null ? this.element_ : null; }
  toJSON() {
    if (this._token !== null) return super.toJSON();
    return { owner: this.owner_, names: this.names_, syntax: this.syntax_, element: this.element_, docs: this.docs_, modes: this.modes_, weak: this.weak_, holds_template_text: this.holds_template_text_ };
  }
}
register_class("element_def", ElementDef);
