// The hand-written parts of `flm:lang/rewrites/userdefs`, spliced into the
// generated stub `api/lang/rewrites/userdefs.js` by `tests/api_surface.rs`:
// the class of the `flm-core` type `Definition`, the class
// `DefinitionBindings` (whose constructor answers a `PlaceholderBindings`),
// the method `UserDefinition.element_def_with` (the protocol for expansion
// hooks), the method `Expander.argument_values` (whose answer holds values of a
// template), the data class `TemplateSpec`, the durable class
// `TemplateLanguage`, the class `ValueBindings` (a `PlaceholderBindings` whose
// `with` and `with_value` answer the same instance), and the data class
// `ExtraValues`, whose `over` the host answers. An import line here is copied
// into the stub.
import { BlockRole } from "flm:model/aspects";
import { Durable, call_form, read_template_value, template_value_form } from "flm:_runtime";

// @hand export Definition
// A user definition: `new Definition(kind, name, args)`, the static
// constructors `macro_`, `environment`, `specials`, and the builder methods.
// `args` is a list of `ArgDef`s or a string of argument codes.
export class Definition {
  constructor(kind, name, args) {
    this.kind = kind;
    this.name = name;
    this.args = args;
    this.content_ = null;
    this.modes_ = DefinitionModes.Both;
    this.defaults = {};
    this.argument_number_offset_ = 0;
    this.block_role_ = BlockRole.DEFAULT;
    this.expand_ = ExpandPolicy.PerPlan;
    this.overrides = false;
    this.docs_ = "";
    this.extra_placeholders = [];
  }
  static macro_(name, args) { return new Definition(DefinitionKind.Macro, name, args); }
  static environment(name, args) { return new Definition(DefinitionKind.Environment, name, args); }
  static specials(trigger, args) { return new Definition(DefinitionKind.Specials, trigger, args); }
  content(template) { this.content_ = template; return this; }
  modes(modes) { this.modes_ = modes; return this; }
  text(template) { return this.content(template).modes(DefinitionModes.Text); }
  math(template) { return this.content(template).modes(DefinitionModes.Math); }
  default(key, template) { this.defaults[key] = template; return this; }
  argument_number_offset(offset) { this.argument_number_offset_ = offset; return this; }
  block_role(role) { this.block_role_ = role; return this; }
  expand(policy) { this.expand_ = policy; return this; }
  overriding() { this.overrides = true; return this; }
  docs(text) { this.docs_ = text; return this; }
  // Mirrors `Definition::extra_placeholder`: adds a placeholder name whose
  // content an expansion hook computes; the templates may write it with a
  // substitution argument when `substitution` is `true`.
  extra_placeholder(name, substitution) { return this.extra_placeholder_with_shape(name, substitution, "content"); }
  // Mirrors `Definition::extra_placeholder_with_shape`: adds such a name with the
  // `Shape` of its values, `"unknown"` where nothing is known of them.
  extra_placeholder_with_shape(name, substitution, shape) {
    this.extra_placeholders.push({ name, substitution, shape });
    return this;
  }
  toJSON() {
    return {
      kind: this.kind, name: this.name, args: this.args, content: this.content_, modes: this.modes_,
      defaults: this.defaults, argument_number_offset: this.argument_number_offset_, block_role: this.block_role_,
      expand: this.expand_, overrides: this.overrides, docs: this.docs_, extra_placeholders: this.extra_placeholders,
    };
  }
}
// @hand method UserDefinition.element_def_with
  // `hook` is a plain object `{ expand(node, cx, xp), policy() }`, recorded
  // under `element_name` and lent.
  element_def_with(owner, element_name, hook) {
    return call(this, "element_def_with", [owner, element_name, lend_expand(element_name, hook)]);
  }
// @hand method Expander.argument_values
  // Mirrors `Expander::argument_values`: the value of each argument and of the
  // body at the use site `site` of the definition of `variant`, as `{ arguments:
  // [{ name, number, value }], body }`.
  argument_values(site, variant) {
    const form = call_form(this, "argument_values", [site, variant]);
    const read = argument => ({ ...argument, value: read_template_value(argument.value) });
    return { arguments: form.arguments.map(read), body: read_template_value(form.body) };
  }
// @hand export DefinitionBindings
// The bindings of a definition's arguments at a use site:
// `new DefinitionBindings(site, variant)` answers them, as an object of the
// class `PlaceholderBindings` (as Rust's `DefinitionBindings::new` answers a
// `Box<dyn PlaceholderBindings>`), so it is not `instanceof DefinitionBindings`.
export class DefinitionBindings extends PlaceholderBindings {
  constructor(site, variant) { return call(MODULE, "DefinitionBindings::new", [site, variant]); }
}
// @hand export TemplateSpec
// Mirrors `TemplateSpec`: what to compile, `new TemplateSpec({ text, mode,
// vocabulary, definition, label, origin_label, user_definition, offset })`,
// writing `{ text, mode, vocabulary: { arity, names?, body?, extras?: [{
// name, substitution?, shape? }], accepted? }, definition, label,
// origin_label, user_definition, offset }`, with `user_definition` and
// `offset` filled with `false` and `0` when left out.
export class TemplateSpec {
  constructor({ text, mode, vocabulary, definition, label, origin_label, user_definition = false, offset = 0 } = {}) {
    this.text = text;
    this.mode = mode;
    this.vocabulary = vocabulary;
    this.definition = definition;
    this.label = label;
    this.origin_label = origin_label;
    this.user_definition = user_definition;
    this.offset = offset;
  }
  toJSON() {
    return {
      text: this.text, mode: this.mode, vocabulary: this.vocabulary, definition: this.definition, label: this.label,
      origin_label: this.origin_label, user_definition: this.user_definition, offset: this.offset,
    };
  }
}
// @hand export TemplateLanguage
// Mirrors `TemplateLanguage`: the template language of the running handler's
// feature: `new TemplateLanguage(lang)`, `lang` the built language a rule, a
// hook or a late-initialization hook was lent. A durable object: the adapter
// builds the language once per feature and registry and answers the same
// token at every later call; the object crosses as `{"@durable": { kind,
// table, index }}`.
export class TemplateLanguage extends Durable {
  constructor(lang) { return call(MODULE, "TemplateLanguage::new", [lang]); }
}
register_class("template_language", TemplateLanguage);
// @hand export ValueBindings
// Mirrors `ValueBindings`: bindings that give each extra placeholder
// (`#{name}`) of a template its value: `new ValueBindings()`, then for each
// placeholder `with(name, tree)`, `tree` a `Tree` (a number segment's content,
// a tree `instantiate` answered), or `with_value(name, value)`, `value` data
// (`null` for no value) in which a `Node` or a `Nodes` is content and an array a
// list; a loop `\Foreach` of the template writes its body for each item of a
// list. Each answers the same instance, holding the new binding.
export class ValueBindings extends PlaceholderBindings {
  constructor() { return call(MODULE, "ValueBindings::new", []); }
  with(name, tree) {
    this._token = call(this, "with", [name, tree])._token;
    return this;
  }
  with_value(name, value) {
    this._token = call(this, "with_value", [name, template_value_form(value, `the value of the placeholder ‘${name}’`)])._token;
    return this;
  }
}
register_class("value_bindings", ValueBindings);
// @hand export ExtraValues
// Mirrors `ExtraValues`: the values a hook computed for the extra
// placeholders of a template, each under the placeholder's name and the text
// of its substitution argument (`null` for none): `new ExtraValues()`, then
// `template(name, substitution, template)` (a variant's template or default
// value, or a template that `compile_template_with` answered),
// `tree(name, substitution, tree)` (`tree` a `Tree`),
// `value(name, substitution, value)` (`value` a value of any type, as the one of
// `ValueBindings`' `with_value`) and
// `no_value(name, substitution)`, each answering the same instance;
// `over(base)` answers the bindings that give an extra placeholder its value
// and every other placeholder the value of `base`. It crosses as the list
// `[{ name, substitution, value }]`, the value `{ template }`, `{ tree }`,
// `{ value }` or `"no-value"`.
export class ExtraValues {
  constructor() { this.entries = []; }
  template(name, substitution, template) {
    this.entries.push({ name, substitution: substitution ?? null, value: { template } });
    return this;
  }
  tree(name, substitution, tree) {
    this.entries.push({ name, substitution: substitution ?? null, value: { tree } });
    return this;
  }
  value(name, substitution, value) {
    const form = template_value_form(value, `the value of the placeholder ‘${name}’`);
    this.entries.push({ name, substitution: substitution ?? null, value: { value: form } });
    return this;
  }
  no_value(name, substitution) {
    this.entries.push({ name, substitution: substitution ?? null, value: "no-value" });
    return this;
  }
  over(base) { return call(MODULE, "ExtraValues::over", [this, base]); }
  toJSON() { return this.entries; }
}
