// The jsuserdefs extension: functions for templates, written as JavaScript
// snippets in the settings. One package, `_`, with one feature, `jsuserdefs`:
// its setting `placeholder_functions` maps the name of a placeholder function
// to a snippet (`functions.js`), and its settings `macros`, `environments` and
// `specials` map the name of a definition to its entry (`definitions.js`).
//
// `read` reads every entry when the settings are read, so that a problem is
// reported where the entry is written, and answers the settings unchanged: a
// function is not data. `register` reads them again, without a problem to
// expect: settings that `read` refuses are not registered.
import { ENTRY, KINDS, TYPES, declare_definition, read_entry } from "./definitions.js";
import { read_function } from "./functions.js";

const FEATURE = "jsuserdefs";

// Every entry of the settings: its `path`, its `name`, and what it holds as
// `read_function` or `read_entry` answers it.
function* entries(settings) {
  for (const [name, snippet] of Object.entries(settings.placeholder_functions ?? {})) {
    yield { path: `placeholder_functions.${name}`, name, ...read_function(snippet) };
  }
  for (const [setting, kind] of Object.entries(KINDS)) {
    for (const [name, entry] of Object.entries(settings[setting] ?? {})) {
      yield { path: `${setting}.${name}`, name, ...read_entry(kind, name, entry) };
    }
  }
}

function read(settings) {
  for (const { path, problem, key } of entries(settings)) {
    if (problem !== undefined) return { error: { path: key === undefined ? path : `${path}.${key}`, detail: problem } };
  }
  return { value: settings };
}

function register(b, settings) {
  // What the functions return depends on their snippets, which the
  // declarations do not hold.
  b.digest_input(JSON.stringify(settings));
  for (const { path, name, definitions, func } of entries(settings)) {
    if (definitions !== undefined) {
      for (const definition of definitions) declare_definition(b, definition, func, `${FEATURE}.${path}`);
    } else {
      b.placeholder_function(name,
        `Defined in the settings, by the entry \`${name}\` of \`${FEATURE}.placeholder_functions\`.`, func);
    }
  }
}

// The schema of the setting that holds the definitions of one kind; `what` says
// what they are, and from what the setting maps to them.
function definitions_schema(what) {
  return {
    type: "object",
    description: `The ${what} to its definition. The function of a definition computes a value from the arguments of `
      + "each use, which the definition's template places where it writes `#{result}`.",
    additionalProperties: { $ref: "#/$defs/FunctionDefinition" },
    "x-flm-marks": ["merge-object-key-values", "remove-key-when-value-is-false"],
  };
}

export default function (ext) {
  ext.package("_", { features: { [FEATURE]: {
    title: "Functions written in the settings",
    docs: "Functions written in JavaScript in the settings. A template applies the placeholder function `f` to the values of "
      + "its placeholders with `#[f]{a, b}`. A macro, an environment or a special character sequence gives its arguments to "
      + "its function, and its template places the result.",
    settings: { config: {
      docs: "The functions, each written as a snippet: a text with one JavaScript expression whose value is a function.",
      schema: {
        type: "object",
        properties: {
          placeholder_functions: {
            type: "object",
            description: "The placeholder functions, by name: "
              + "`myext.fullname: '(given, family) => chars_text(given) + \" \" + chars_text(family)'` defines the function "
              + "that the template of a user definition applies to its arguments `given` and `family` with "
              + "`#[myext.fullname]{given, family}`. A name is made of letters, digits, `.`, `_` and `-`.",
            additionalProperties: {
              type: "string",
              description: "One JavaScript expression whose value is a function. The function receives the values of the "
                + "references as positional parameters, in the order written, and returns the value of the placeholder. "
                + "Content, such as an argument of a user definition, arrives as a sequence of nodes, whose characters "
                + "`chars_text(x)` returns. The names `chars_text` and `read_chars` of the module `flm:lang/text` "
                + "and the class `Nodes` of the module `flm:techy/node` are in scope.",
            },
            "x-flm-marks": ["merge-object-key-values"],
          },
          macros: definitions_schema("macros: a map from a macro's name, without the backslash,"),
          environments: definitions_schema("environments: a map from an environment's name"),
          specials: definitions_schema("special character sequences: a map from the characters of a sequence"),
        },
        $defs: { FunctionDefinition: ENTRY, ...TYPES },
      },
    } },
    read,
    register,
  } } });
}
