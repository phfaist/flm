// The definitions that the settings of `jsuserdefs` hold: macros, environments
// and special character sequences whose use gives its arguments to a function
// and places what the function returns, under the name `result`, in a template.
import { Mode } from "flm:lang/mint";
import {
  DefinitionBindings, DefinitionKind, DefinitionModes, ExpandPolicy, Expansion, ExtraValues, TemplateLanguage, TemplateSpec,
  UserDefinition, compile_template_with,
} from "flm:lang/rewrites/userdefs";
import { DefinitionData, element_name_under, expand_in_tree_rule_for } from "flm:stdlib/features/userdefs";
import { read_function } from "./functions.js";

// The name of a template that stands for what the function returned.
const RESULT = "result";
// The template of an entry that writes none.
const RESULT_TEMPLATE = `#{${RESULT}}`;
const FUNCTION_FAILED = "jsuserdefs.function-failed";
// The kind of the error that `variant_for_use` throws for a definition whose
// template does not compile, and the identifier of the diagnostic for its use.
const BAD_DEFINITION = "flm.userdefs.bad-definition";

// The JSON Schema of an entry of `userdefs`, from which that of an entry of
// `jsuserdefs` is made, and the types that its keys refer to (`$defs`), without the
// type of the key `expand`, which an entry of `jsuserdefs` does not have.
const { $defs: { ExpandPolicy: _, ...TYPES }, ...USERDEFS_ENTRY } = DefinitionData.entry_schema();

export { TYPES };

// The JSON Schema of an entry: the keys of an entry of `userdefs` as they are,
// but `content`, which has a default here, and `expand`, which is left out: only
// the hook of a definition can compute its uses, so every plan expands them; and
// the key `function`.
export const ENTRY = {
  ...USERDEFS_ENTRY,
  required: ["function"],
  description: "The definition of a macro, an environment or a special character sequence whose output a function computes. "
    + "The keys are those of a definition of the feature `userdefs`, with the same meaning, except `expand`, and the key "
    + "`function`. In `content`, `#{result}` stands for what the function returned, for example "
    + "`\\Foreach{a}{#{result}}[join={, }]{\\emph{#{a}}}` for a list. A default value may not refer to `result`. Every use of "
    + "the definition is expanded, in every output.",
  properties: entry_properties(USERDEFS_ENTRY.properties),
};

function entry_properties({ expand: _, ...properties }) {
  return {
    function: {
      type: "string",
      description: "One JavaScript expression whose value is a function. The function receives one object, `args`: the "
        + "value of the argument `who` is `args.who`, the value of the argument that the template writes `#1` is "
        + "`args[1]`, and the body of an environment is `args.body`. Each is a sequence of nodes, whose characters "
        + "`chars_text(args.who)` returns, or `null` for an argument that is left out and has no default value. An "
        + "argument with the syntax `comma-list` is an array of such sequences, and one with the syntax `key-vals` an "
        + "object: `args.o.unit` is the value of the key `unit`, and `true` for a key written without a value. What "
        + "the function returns is the value of `#{result}`: a text is written as its characters, never read as "
        + "markup. The names `chars_text` and `read_chars` of the module `flm:lang/text` and the class "
        + "`Nodes` of the module `flm:techy/node` are in scope.",
    },
    ...properties,
    content: { ...properties.content, default: RESULT_TEMPLATE },
  };
}

// The keys of an entry.
const KEYS = Object.keys(ENTRY.properties);

// The kind of the definitions of each setting.
export const KINDS = {
  macros: DefinitionKind.Macro,
  environments: DefinitionKind.Environment,
  specials: DefinitionKind.Specials,
};

// The definitions of the kind `kind` that `entry`, written under `name`, declares:
// `{ definitions, func }`, one definition or one per parsing mode, all with the
// function `func`; or `{ problem, key }`, the condition that the entry violates
// as `read_function` words it, and the key at fault, if it is known.
//
// The host checks no value of the settings against their schema before `read`, so
// the script checks here what `ENTRY` states and `DefinitionData` cannot: the keys,
// `function` among them. `DefinitionData` reads and checks the other values.
export function read_entry(kind, name, entry) {
  if (entry === null || typeof entry !== "object" || Array.isArray(entry)) {
    return { problem: `must be a map, not ‘${JSON.stringify(entry)}’` };
  }
  const unknown = Object.keys(entry).find(key => !KEYS.includes(key));
  if (unknown !== undefined) {
    return { problem: `unknown key ‘${unknown}’; the keys are ${KEYS.map(key => `‘${key}’`).join(", ")}`, key: unknown };
  }
  const { function: snippet, ...data } = entry;
  if (snippet === undefined) return { problem: "must have the key ‘function’" };
  const { func, problem } = read_function(snippet);
  if (problem !== undefined) return { problem, key: "function" };
  data.content ??= RESULT_TEMPLATE;
  const extra_placeholders = [{ name: RESULT, substitution: false, shape: "unknown" }];
  try {
    const definitions = new DefinitionData(data).definitions(kind, name);
    const expand = ExpandPolicy.Always;
    return { definitions: definitions.map(form => new UserDefinition({ ...form, expand, extra_placeholders })), func };
  } catch (error) {
    return { problem: error.message };
  }
}

// The definition as an author writes it in a document.
function display_name({ kind, name }) {
  return kind === DefinitionKind.Macro ? `\\${name}` : kind === DefinitionKind.Environment ? `\\begin{${name}}` : name;
}

// Declares `definition`, whose uses give their arguments to `func`. `place`
// says where the settings define it (`jsuserdefs.macros.NAME`).
export function declare_definition(b, definition, func, place) {
  const declared = definition.definition();
  if (declared.args.some(arg => arg.name === RESULT)) {
    throw new Error(`Invalid argument name ‘${RESULT}’ in ‘${place}’: this name stands for what the function returns`);
  }
  const element = element_name_under("jsuserdefs", declared);
  b.element(definition.element_def_with(b.feature(), element, expansion(declared, func)));
  b.element_type_text(element,
    `A use of \`${display_name(declared)}\`, defined in the settings, by the entry \`${place}\`: it stands for the `
    + "definition's template, in which a function computes a value from the arguments.");
  if (declared.overrides) b.override_callable(declared.kind, declared.name);
  b.lowering_rule(expand_in_tree_rule_for(element, declared));
  if (Object.keys(declared.defaults).length > 0) {
    b.late_init({ late_init: lang => check_defaults(declared, lang, place) });
  }
}

// The hook that expands the uses of `declared`: it calls the function once,
// then places its value in the template. A use of a definition whose template
// does not compile is reported as a use of such a definition of `userdefs` is,
// and its source text stands in its place.
function expansion(declared, func) {
  return {
    policy: () => ExpandPolicy.Always,
    expand(node, cx, xp) {
      let variant;
      try {
        variant = cx.definition().variant_for_use(node);
      } catch (error) {
        if (error.data?.core_kind !== BAD_DEFINITION) throw error;
        const { detail, data } = error.data;
        return Expansion.Emit(xp.recover(cx, node, {
          id: BAD_DEFINITION, severity: "error", message: detail, data, at: node,
        }));
      }
      const args = function_input(declared, xp.argument_values(node, variant));
      const base = new DefinitionBindings(node, variant);
      let bindings;
      try {
        // `over` refuses an answer of the function that is no value of a template.
        bindings = new ExtraValues().value(RESULT, null, func(args)).over(base);
      } catch (error) {
        bindings = new ExtraValues().no_value(RESULT, null).over(base);
        const name = display_name(declared);
        const detail = error instanceof Error ? error.message : String(error);
        xp.diagnose({
          id: FUNCTION_FAILED, severity: "error", message: `Function of ‘${name}’ failed: ${detail}`,
          data: { name, detail }, at: node,
        });
      }
      return Expansion.Emit(xp.instantiate(cx, node, variant.template(), bindings));
    },
  };
}

// The object that a function receives: the value of each argument under its
// number and under its name, and the body of an environment under `body`. A
// key has the meaning that a template gives it: a name goes before a number,
// and `body` before a name.
function function_input(declared, { arguments: args, body }) {
  return Object.fromEntries([
    ...args.filter(({ number }) => number !== null).map(({ number, value }) => [number, value]),
    ...args.filter(({ name }) => name !== null).map(({ name, value }) => [name, value]),
    ...(declared.kind === DefinitionKind.Environment ? [["body", body]] : []),
  ]);
}

// Refuses a default value that refers to the result: the function receives the
// default values, so it is called after they are computed. A default value that
// does not compile is left to the compilation of the definition, which reports
// it; a path below an argument is therefore accepted here, whatever the argument
// holds.
function check_defaults(declared, lang, place) {
  const language = new TemplateLanguage(lang);
  const vocabulary = {
    arity: declared.args.length, names: declared.args.map(arg => arg.name ?? null),
    shapes: declared.args.map(() => "unknown"),
    body: declared.kind === DefinitionKind.Environment, extras: declared.extra_placeholders,
  };
  const modes = {
    [DefinitionModes.Both]: [Mode.Text, Mode.Math], [DefinitionModes.Text]: [Mode.Text], [DefinitionModes.Math]: [Mode.Math],
  }[declared.modes];
  for (const [key, text] of Object.entries(declared.defaults)) {
    for (const mode of modes) {
      let compiled;
      try {
        compiled = compile_template_with(new TemplateSpec({
          text, mode, vocabulary, definition: display_name(declared), label: `default ${key}`, origin_label: place,
          offset: declared.argument_number_offset,
        }), lang, language);
      } catch {
        continue;
      }
      if (compiled.placeholders().some(({ target }) => target.extra === RESULT)) {
        throw new Error(`Invalid default value for argument ‘${key}’ in ‘${place}’: a default value may not refer to ‘${RESULT}’`);
      }
    }
  }
}
