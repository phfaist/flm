# jsuserdefs

The extension `jsuserdefs` lets you write JavaScript functions in the settings of an FLM
document or of a package. A function can split a text into a list, change its letters to
capitals, or compute any other value from the arguments of a command. The extension provides
one feature, `jsuserdefs`, with four settings:

| setting | what it defines |
|---|---|
| [`placeholder_functions`](#placeholder-functions) | functions that a template applies to values, as in `#[words]{items}` |
| [`macros`, `environments`, `specials`](#macros-environments-and-special-character-sequences) | macros, environments and special character sequences whose output a function computes from their arguments |

The extension is compiled into the `flm` program, so you do not need to install it. List it
under `use` in the front matter of the document, or in the manifest of a package, as in the
examples below. The functions run in the JavaScript engine of the program. A program that is
built without this engine cannot use the extension.

## Writing a function

A function is written as a *snippet*: a text that contains one JavaScript expression whose
value is a function. For instance, this snippet returns the list of the words of its
parameter:

```js
content => chars_text(content).split(" ")
```

A snippet can use the built-in objects of JavaScript, such as `Math` and `JSON`, and three
functions for FLM content:

| function | what it returns |
|---|---|
| `chars_text(content)` | the characters of `content` as a string, or `null` if `content` contains a command, an environment, a special character sequence (such as `~`) or mathematics |
| `read_chars(content)` | an object whose field `text` contains the same characters, as in `read_chars(content).text`; it throws an exception where `chars_text` returns `null` |
| `Nodes.from([a, b])` | one content that joins `a` and `b`, each of which is content or one node of content; the array can have any number of items, and `Nodes.from([])` is empty content |

Use `read_chars` if content with a command in it must be reported as an error, with a
message that states the requirement. Use `chars_text` if the function treats this case
itself.

`Nodes.from` throws an exception if an item is neither content nor a node, for instance if it
is a string or `null`. To write a string next to content, return an object that contains both,
and write both in the template, as in the environment `aside`
[below](#macros-environments-and-special-character-sequences). An argument that is left out can
be `null`, so test for `null` before you join it.

A snippet cannot import a module. It has no access to files, to the network or to the
current time.

### The values that a function receives

- **Content** is FLM markup that has been parsed: an argument of a command, the body of an
  environment, or a text of the metadata that is written in FLM markup, such as the title.
  The function receives it as a sequence of nodes (an object of the class `Nodes` of the
  extension interface). Read its characters with `chars_text` or `read_chars`, or its nodes
  with `for (const node of content)`: each command, each formula and each run of characters
  is a node.
- **An argument with the syntax `comma-list`** is an array, whose items are content. For the
  argument `{Ada, Bob}`, `args.names` has two items, and `args.names.map(chars_text)` returns
  `["Ada", "Bob"]`.
- **An argument with the syntax `key-vals`** is an object that holds the keys which the
  document writes. For the argument `[unit=km, log]`, `args.options.unit` is content, and
  `args.options.log`, which is written without a value, is `true`. `args.options.scale`, which
  is not written, is `undefined`. The declaration of the argument lists the keys that it
  accepts: `{syntax: key-vals, name: options, keys: [{name: unit}, {name: log}, {name: scale}]}`.
  A document that writes another key is reported with the error `flm.key-vals.unknown-key`.
  With `additional_keys: true`, the argument accepts every key.
- **Data** is received as the corresponding JavaScript value: a string, a number, a boolean,
  an array or an object. A field of the metadata that is not written in FLM markup is data,
  for instance a year that the document declares as an integer. An array or an object of the
  metadata can contain content, such as the name of an author.
- **An absent value** is `null`, for instance an optional argument that is left out and has
  no default value. `chars_text` and `read_chars` accept only content, so test for `null`
  first: `args.word === null ? "" : chars_text(args.word)`.

### The value that a function returns

| returned value | what a placeholder writes for it |
|---|---|
| a string | its characters, which are never parsed as FLM markup |
| a number, `true` or `false` | its characters, such as `6.5` or `true` |
| `null`, or nothing | nothing: the value is absent |
| content that the function received, one node of it, or the result of `Nodes.from` | this content, with its markup |
| an array | a list, whatever its items are: the template writes them with the loop `\Foreach`, or gives them to a command that reads a list, as in `\ref{#{result}}` |
| an object | a map: the template writes the value of one key, as in `#{result.key}` or, for a loop variable `a`, `#{a.key}`, or gives the map to a command as its options, as in `\includegraphics[#{result}]{…}` |

Write the markup in the template, around the placeholder, since a returned string is not
parsed: the template `\emph{#{result}}` emphasizes the string.

A placeholder that stands for a list or a map anywhere else is reported as an error
(`flm.userdefs.unwritable-value`).

A function can thus compute the options of a command. A template alone can give a default
value to an option, by an entry before the placeholder: with
`\includegraphics[width=5cm, #{options}]{#{file}}`, the last entry of a key counts. In the
following document, the function of `\picture` adds a default width to the options that the
document writes, and `\picture` gives the resulting map to `\includegraphics`. The argument `options` is declared
with `additional_keys: true`, since its keys are those of `\includegraphics`, which reports
a key that it does not accept. The first image has a width of 5 cm, and the second one a
width of 2 cm and an alternative text:

```flm
---
flm:
  use: [jsuserdefs]
  features:
    jsuserdefs:
      macros:
        picture:
          args: [{syntax: key-vals, name: options, additional_keys: true}, {syntax: mandatory, name: file}]
          function: 'args => ({width: "5cm", ...args.options})'
          content: '\begin{figure}\includegraphics[#{result}]{#{file}}\end{figure}'
---
\picture{plot.png}

\picture[width=2cm, alt={A plot, before and after}]{plot.png}
```

An array of contents is therefore a list, with one item for each content. To return one
content that joins several, use `Nodes.from`. In the following document, the macro `\commands`
returns the list of the commands in its argument, and the macro `\swap` returns one content
(the section [Macros, environments and special character
sequences](#macros-environments-and-special-character-sequences) explains the settings):

```flm
---
flm:
  use: [jsuserdefs]
  features:
    jsuserdefs:
      macros:
        commands:
          args: [{syntax: mandatory, name: text}]
          function: 'args => [...args.text].filter(node => node.is_callable())'
          content: '\Foreach{c}{#{result}}[join={ / }]{#{c}}'
        swap:
          args: [{syntax: mandatory, name: first}, {syntax: mandatory, name: second}]
          function: 'args => Nodes.from([args.second, args.first])'
---
\commands{The \emph{first} and the \textbf{last} word}; \swap{\emph{Ada}}{Bob and }.
```

The output is "first / last; Bob and Ada.", with the words "first" and "Ada" emphasized and
the word "last" in bold.

The function of a macro whose arguments are a list and a map works on an array and an
object:

```flm
---
flm:
  use: [jsuserdefs]
  features:
    jsuserdefs:
      macros:
        axes:
          args: [{syntax: key-vals, name: options, keys: [{name: unit}, {name: reversed}]}, {syntax: comma-list, name: names}]
          function: |
            ({options, names}) => ({
              names: options?.reversed ? [...names].reverse() : names,
              count: names.length,
              unit: options?.unit,
            })
          content: '\Foreach{n}{#{result.names}}[join={, }]{\emph{#{n}}} (#{result.count}\IfValueT{#{result.unit}}{, in #{result.unit}})'
---
\axes[unit=km, reversed]{width, height}; \axes{time}.
```

The output is "height, width (2, in km); time (1).", with the three names emphasized. An
optional argument that is left out is `null`, so the function reads its keys with `?.`.

## Placeholder functions

A *template* is FLM text with placeholders, such as the `content` of a definition of the
feature `userdefs` or the text of a piece of the metadata. The placeholder `#{name}` writes
a value. The placeholder `#[f]{a, b}` calls the *placeholder function* `f` with the values
of `a` and `b`, and stands for the value that `f` returns.

The setting `placeholder_functions` maps the name of each function to its snippet. The
function receives the values as its parameters, in the order in which they are written in
the braces:

```flm
---
flm:
  use: [jsuserdefs]
  features:
    jsuserdefs:
      placeholder_functions:
        myext.fullname: '(given, family) => chars_text(given) + " " + chars_text(family).toUpperCase()'
        words: 'content => chars_text(content).split(" ")'
    userdefs:
      macros:
        person:
          args: [{syntax: mandatory, name: given}, {syntax: mandatory, name: family}]
          content: '#[myext.fullname]{given, family}'
        listed:
          args: [{syntax: mandatory, name: items}]
          content: '\Foreach{word}{#[words]{items}}[join={, }]{\emph{#{word}}}'
---
\person{Ada}{Lovelace}: \listed{one two three}.
```

The output is "Ada LOVELACE: one, two, three.", with each of the three words emphasized.

The name of a function consists of letters, digits, `_`, `-` and `.`. In a package, begin
the name with a prefix, as in `myext.fullname`, to avoid a conflict with a function of
another package.

If a placeholder function throws an exception, or returns a value that is not in the table
above, the error `flm.userdefs.placeholder-function-failed` is reported where the template
is used. The message contains the name of the function and the message of the exception. In
a user definition and in a piece of the metadata, the placeholder then writes nothing, and
the rest of the template is written.

## Macros, environments and special character sequences

The settings `macros`, `environments` and `specials` define commands, as the settings of the
same names of the feature `userdefs` do. In addition, each definition has a function, which
computes a value from the arguments of each use:

```flm
---
flm:
  use: [jsuserdefs]
  features:
    jsuserdefs:
      macros:
        initials:
          args: [{syntax: chars-group, name: who}]
          function: 'args => chars_text(args.who).split(" ").map(w => w[0]).join("")'
        authors:
          args: [{syntax: chars-group, name: names}]
          function: 'args => chars_text(args.names).split(";").map(n => n.trim())'
          content: '\Foreach{a}{#{result}}[join={, }, join_last={ and }]{\emph{#{a}}}'
      environments:
        aside:
          args: [{syntax: mandatory, name: mark}]
          function: 'args => ({mark: chars_text(args.mark).toUpperCase(), content: args.body})'
          content: '#{result.mark} (#{result.content})'
---
\initials{Ada Lovelace} is one of \authors{Ada Lovelace; Bob Noyce}.
\begin{aside}{nb}Both are \emph{famous}.\end{aside}
```

The output is "AL is one of Ada Lovelace and Bob Noyce. NB (Both are famous.)", with the two
names and the last word emphasized.

**The keys of a definition.** The key `function` contains the snippet and is required. The
other keys are those of a definition of `userdefs`, with the same meaning: `args`,
`content`, `defaults`, `argument_number_offset`, `block_role`, `overrides` and `docs`. The
key `expand` of `userdefs` is not available: each use of the definition is replaced by its
expansion in every output.

**The arguments.** The function is called once for each use of the command, with one object,
`args`:

| key | value |
|---|---|
| `args.who` | the argument named `who` |
| `args[1]` | the argument that the template writes as `#1` |
| `args.body` | the body, for an environment |

An argument that is left out has its default value, or is `null` if it has none. The default
value of an argument with the syntax `key-vals` or `comma-list` is the text between the
delimiters of the argument, as in `defaults: {options: 'unit=m'}`.

Declare an argument that the function reads as characters with the syntax `chars-group`: a
character such as `~` is then an ordinary character. `chars_text` returns `null` for such an
argument only if a brace group inside the argument contains a command. An argument with the
syntax `verbatim`, written in a document, always consists of characters.

**The template.** The key `content` is the template that replaces the use. It writes the
value that the function returned as `#{result}`, and can also write the arguments, as in
`#{who}`. The default template is `#{result}`. As in `userdefs`, `content` can also be a map
with one template for each parsing mode, such as
`{text: '\emph{#{result}}', math: 'x_{#{result}}'}`. With this template and the result
`"max"`, a use in text mode gives `\emph{max}`, and a use in a formula gives
`x_{\text{max}}`. The name `result` is available in `content` only: a default value cannot
refer to it, and no argument can have this name.

**In a formula**, the output of a placeholder depends on the type of the value:

- A number is written as its characters. For instance, with `content: {math: 'x_{#{result}}'}`
  and the result 3, a use in a formula gives `\(x_{3}\)`.
- A string, `true` or `false` is written as the argument of the command `\text`, so the formula
  shows its characters literally. For instance, with the same template and the result
  `"a_b & c"`, the subscript shows these characters, and none of them is read as LaTeX.
- Content is written with its commands. For instance, `\(\swap{\alpha}{\beta^2}\)`, with the
  macro `\swap` of the section [The value that a function
  returns](#the-value-that-a-function-returns), gives `\(\beta^2\alpha\)`.

A function can therefore return a part of a formula that it received in an argument, or several
such parts joined with `Nodes.from`. Write any other command of the formula in the template. For
instance, with the function `args => ({num: args.of, den: 2})` and
`content: {math: '\frac{#{result.num}}{#{result.den}}'}`, a use with the argument `\alpha` gives
`\(\frac{\alpha}{2}\)`.

**A function that fails.** If the function throws an exception, or returns a value that is
not in the table above, the error `jsuserdefs.function-failed` is reported at the use, with
the message of the exception. `result` is then absent, and the rest of the template is
written.

**A name that another feature defines.** A command that is defined in `jsuserdefs` and in
another feature, such as `userdefs`, is reported as a duplicate definition, and the document
is not processed. To use the definition of `jsuserdefs`, write `overrides: true` in it. You
can also order the two features under `flm`, as in `feature_order: 'userdefs < jsuserdefs'`:
the definition of the last feature is then used.

### The recomposed LaTeX

In the recomposed LaTeX (the profile `latex-recomposed`), each use of a definition of
`jsuserdefs` is written as its expansion, while a definition of `userdefs` is in general
written as a LaTeX macro.

A definition of `userdefs` can use the commands of `jsuserdefs` in its `content`. If it passes
one of its own arguments to such a command, as in `content: 'Dr. \initials{#1}'`, then each
use of the definition is written as its expansion, because the function must receive the
argument of each use. If it passes none, as in `content: '#1 (\initials{Bob Noyce})'`, the
definition is written as a LaTeX macro.

The section "When a definition is written as a LaTeX definition" of the [rendering
guide](../../../docs/rendering.md#when-a-definition-is-written-as-a-latex-definition)
describes which definitions become LaTeX macros.

## Functions in a package

A package can define functions for every document that uses it. For this purpose, a package
that contains only settings is enough. For instance, create the file
`_flmextensions/myext.yaml` in the folder of the document:

```yaml
extension:
  description: Functions for names
flm:
  use: [jsuserdefs]
  features:
    jsuserdefs:
      placeholder_functions:
        myext.initial: 'name => chars_text(name).slice(0, 1) + "."'
```

A document with `use: [myext]` can then write `#[myext.initial]{given}` in its templates.

The entries of the document and of the packages that it uses are combined by name, in each
of the four settings. If several of them contain an entry of the same name, one entry
replaces the others as a whole:

- the entry of the document replaces the entries of the packages;
- the entry of a package replaces the entries of the packages that it uses;
- two different entries in packages that do not use each other are reported as an error,
  unless the document contains an entry of this name.

In `macros`, `environments` and `specials`, the value `false` in place of a definition
removes the definition of this name that a package contains.

## Problems in the settings

A problem in one of the four settings stops the command before the document is processed.
The following problems are reported at the place of the setting in the front matter or in
the manifest, and the message states the name of the entry:

- the function is not a text, or a definition does not have the key `function`;
- the snippet is not a valid JavaScript expression;
- the evaluation of the snippet throws an exception;
- the value of the snippet is not a function;
- a definition has an unknown key.

The following problems are reported with the name of the entry, without a place:

- the name of a placeholder function contains a character that is not allowed;
- an argument has the name `result`;
- a default value refers to `result`.
