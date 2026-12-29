# FLM language syntax

FLM is a LaTeX-like markup language for writing documents. The author of an FLM
document marks up each part of the document according to what the part is, such
as emphasized text, a heading, a reference, mathematics, or code that is
reproduced exactly as written. As in LaTeX, a command begins with a backslash,
`{…}` groups content, and `\begin{…}` … `\end{…}` encloses an environment. A
*backend* converts a document into one output format, such as HTML
([`BackendDef`](crate::core::registry::BackendDef); see [backends, lowering and
outputs](crate::guide::concepts_overview#backends-lowering-and-outputs)). How a
construct appears in the output depends on the backend.

This chapter is the reference of the language for authors. It describes how
the source is read, how the text is divided into paragraphs and blocks, and
every command and environment of the standard features
([`stdlib`](crate::stdlib)), with the output that each one produces. The output
samples are printed by the [text backend](crate::stdlib::backends::text), which
writes plain text. Other backends write the same document in other formats.
For instance, the [`latex-recomposed`
backend](crate::stdlib::backends::latex_recomposed) writes the document back as
LaTeX source; this chapter calls its output the *recomposed LaTeX*.

FLM borrows the syntax of LaTeX, but not the way TeX processes a document. The
parser does not expand macros, and the body of a document cannot define
commands or set counters. The library numbers the constructs of the document,
resolves the references and expands the user definitions after the whole
document is parsed.

Each command and environment is represented by an *element*
([`ElementSpec`](crate::model::element::ElementSpec)), which is defined in a
*feature*. A feature ([`FlmFeature`](crate::core::registry::FlmFeature)) is a
Rust value that groups related elements together with the rules that process
them. A program that processes FLM documents, such as the `flm` command-line
program, selects the features it uses and configures each of them. From these
features, the program builds a [*registry*](crate::core::registry), which
contains all the definitions that a document can use and the rules that
process them (see [features and
packages](crate::guide::concepts_overview#features-and-packages)). The registry
is built before any document is read. This chapter describes the standard
features in their default configuration. A program that registers other
features offers other commands, which are written with the same syntax. [The
extension guide](crate::guide::extending) shows how to write a feature.

## An example document

The following document contains a heading, emphasized text, a user
definition, an equation and two references:

```text
\section{Introduction}\label{sec:intro}

This is \emph{emphasized} text by \myname.

\begin{equation}
  E = mc^2
\end{equation}

See \ref{sec:intro} and \ref{sec:missing}.
```

The text backend prints this document as follows:

```text
Introduction
============

This is emphasized text by FLM.

  \begin{equation}
    E = mc^2\tag*{(1)}
  \end{equation}

See Introduction and sec:missing.
```

The constructs of this example show how the language works:

- `\emph{…}` is a *macro* with one argument. It marks its argument as
  emphasized. Plain text cannot show emphasis, so the text backend prints the
  argument alone.
- `\label{sec:intro}` gives the label `sec:intro` to the heading before it. It
  is a *field*: data that the heading reads, and not a command of its own (see
  [labels and references](#labels-and-references)). Headings are not numbered
  by default, so `\ref{sec:intro}` expands to the title of the labeled heading.
- `\myname` is a *user definition*: a macro that is replaced by a template.
  User definitions are declared in settings, for instance in the front matter
  of the document, and not in its body (see [author
  definitions](#author-definitions)). In this example, the template of
  `\myname` is the text `FLM`.
- With the math processor `math-passthrough` or `math-mathjax` (see
  [mathematics](#mathematics)), the text backend prints a formula as its LaTeX
  source and writes the number of an equation as `\tag*{(1)}`.
- The reference `\ref{sec:missing}` is an error, because no construct of the
  document has the label `sec:missing`. The reference expands to its label. By
  default, the `flm` program writes no output for a document with errors; the
  output above is written with the option `--continue-with-errors` (see
  [documents with
  errors](crate::guide::command_line#documents-with-errors)).

## How the source is read

The source of an FLM document is encoded in UTF-8. Most characters are
ordinary text. The parser gives a special meaning to the following characters
and sequences:

| written | meaning |
|---|---|
| `\` followed by letters, or by one other character | a command: a macro, or `\begin`/`\end` of an environment |
| `{` … `}` | a group |
| `%%` up to the end of the line | a comment |
| a blank line | a paragraph break |
| `\(` … `\)`, `\[` … `\]` | inline and display mathematics |
| `~` | a non-breaking space |
| a lone `%`, and `$` | an error (see below) |

This table shows the syntax under the default *parsing settings*
([`FlmParsing`](crate::lang::FlmParsing)). There are three parsing settings:

- [`comments`](crate::lang::FlmParsing::comments) switches the recognition of
  comments on or off. Comments are on by default.
- [`comment_prefix`](crate::lang::FlmParsing::comment_prefix) is the sequence
  of characters that starts a comment, `%%` by default.
- [`dollar_math`](crate::lang::FlmParsing::dollar_math), when it is on, makes
  `$…$` delimit inline mathematics and `$$…$$` display mathematics. It is off
  by default.

A program sets the parsing settings when it builds its registry
([`RegistryInputs::parsing`](crate::core::registry::RegistryInputs::parsing)).
The `flm` program reads them from the key `flm.parsing` of the document's front
matter (see the [command-line
guide](crate::guide::command_line#configuration-files-and-document-front-matter)).
An included file can set its own parsing settings for its content (see
[including files](#including-files)).

A comment starts with two characters, `%%`, and not with a single `%` as in
LaTeX. Under the default settings, a lone `%` is an error
([`PercentForbidden`](crate::lang::PercentForbidden),
`flm.lang.percent-forbidden`). The `%` is kept in the text as an ordinary
character, and the rest of the document is parsed normally. FLM reports a lone
`%` because it is ambiguous: an author may mean a percent sign, or, out of habit
from LaTeX, the start of a comment. Write `\%` for a percent sign, as in
`add 10\% to the total`, and `%%` to start a comment. If comments are on and
the comment prefix is `%`, a lone `%` starts a comment, as in LaTeX, and it is
not an error
([`FlmParsing::percent_forbidden`](crate::lang::FlmParsing::percent_forbidden)).

When `dollar_math` is off, which is the default, a `$` is also an error
([`DollarMathDisabled`](crate::lang::DollarMathDisabled),
`flm.lang.dollar-math-disabled`), and the `$` is kept in the text as an
ordinary character. The reason is again an ambiguity: a `$` meant as a dollar
sign would start mathematics if the program switched `dollar_math` on, so the
meaning of the document would depend on this setting. Write `\$` for a dollar
sign; it works under either setting.

### Writing a character that means something else

Each of the following nine sequences, offered by the standard
[`literals`](crate::stdlib::features::literals) feature, produces one character
as ordinary text:

| written | character |
|---|---|
| `\%` | `%` |
| `\#` | `#` |
| `\&` | `&` |
| `\$` | `$` |
| `\ ` (a backslash and a space) | a space |
| `\{` | `{` |
| `\}` | `}` |
| `\textbackslash` | `\` |
| `~` | a non-breaking space, U+00A0 |

FLM gives a special meaning to fewer characters than LaTeX: for instance, `&`
and `#` are ordinary characters in running text. However, `&` separates the
entries of a [table of cells](#tables-of-cells), `#` introduces a placeholder
in the template of an [author definition](#author-definitions), and `$` starts
mathematics when `dollar_math` is on. The sequences of this table produce their
character in all of these places, so that you can write these characters
without knowing where they have a special meaning.

`\ ` produces a space, and `~` produces a non-breaking space: an output that
wraps lines does not break a line at a non-breaking space. Both count as
whitespace where whitespace is removed from the text (see [paragraphs, blocks
and typography](#paragraphs-blocks-and-typography)). They are removed:

- at the start and at the end of a paragraph;
- on both sides of a [displayed item](#displayed-items), such as a displayed
  formula;
- before a command that removes the whitespace before it, such as
  [`\cite`](#citations) and [`\footnote`](#xnotes): `word~\cite{a}` prints the
  same as `word\cite{a}`.

Also, a `~` or a `\ ` alone between two blank lines does not make a paragraph.
Everywhere else, `\ ` and `~` are kept where they are written. A `~` is never
merged with the whitespace around it: `a~~b` produces two non-breaking spaces.

The non-breaking space character (U+00A0) typed directly in the source is an
ordinary character of the text: the rules above for `~` and `\ ` do not apply
to it.

A passage with many special characters is easier to write as [verbatim
content](#verbatim-content), which reproduces its characters exactly as written
and may contain an unbalanced brace.

The command `\@` produces no character. It indicates to LaTeX whether a period
ends a sentence, so that LaTeX can choose the space after the period. Written
after a period, as in `cf.\@ the appendix`, `\@` indicates that the period ends
an abbreviation. Written before a period that follows a capital letter, as in
`NASA\@.`, it indicates that the period ends a sentence. The recomposed LaTeX
writes `\@` back; the other outputs leave it out.

### Macros

A macro is written `\name`, where the name is a sequence of ASCII letters, or
`\c`, where `c` is a single character other than a letter. This is the rule of
TeX; for instance, `\\`, `\(` and `\[` are commands whose name is one
character. A macro whose name consists of letters removes the whitespace that
follows it, as in LaTeX. For instance, if `\version` is a macro without
arguments that expands to `1.0`, then `\version.` and `\version .` both print
`1.0.`. To keep a space after such a macro, write `\ `: `\version\ is` prints
`1.0 is`. The whitespace after a closing brace is kept: `\emph{a} b` keeps its
space.

The arguments of a macro are part of its declaration; the parser does not infer
them from the source. Each argument is read according to one of the *standard
argument kinds* ([`ArgStdKind`](crate::lang::mint::ArgStdKind)), or by a parser
specific to the feature, for a syntax that no standard kind covers. The
commands of the standard features use the following kinds:

| written | argument kind | example |
|---|---|---|
| `{…}`, or a single token | [mandatory](crate::lang::mint::ArgStdKind::Mandatory) | `\emph{text}`, `\emph x` |
| `[…]`, may be left out | [optional](crate::lang::mint::ArgStdKind::Optional) | `\verbcode[python]+…+` |
| `*`, may be left out | [star](crate::lang::mint::ArgStdKind::Star) | `\section*{Title}` |
| `[key=value,…]`, may be left out | [key-value argument](crate::lang::mint::ArgStdKind::KeyVals) | `\ref[noprefix]{sec:a}` |
| `{…,…}` | [comma-separated argument](crate::lang::mint::ArgStdKind::CommaList) | `\cite{knuth84,lamport94}` |
| `{…}` read as plain characters | [character group](crate::lang::mint::ArgStdKind::CharsGroup) | `\label{sec:intro}` |
| raw text between a pair of delimiters | [verbatim](crate::lang::mint::ArgStdKind::Verbatim) | `\verbtext+a{b}\c+` |
| field macros written after the command | [tack-on argument](crate::lang::mint::ArgStdKind::TackOn) | `\section{Title}\label{sec:a}` |

Arguments of other standard kinds, such as a group between parentheses
(`\m(arg)`) or a subscript and a superscript (`\m_{a}^{b}`), can be declared in
a feature or in a [user definition](#author-definitions).
[`ArgStdKind`](crate::lang::mint::ArgStdKind) describes all standard kinds.

When no brace follows, a mandatory argument consists of a single token:
`\emph xy` is `\emph{x}` followed by `y`. In a *character group*, commands and
special character sequences are not recognized: a backslash and a `~` are
ordinary characters there. For instance, `\label{sec:a~b}` defines the label
`sec:a~b`. Comments and nested braces are still recognized inside a character
group ([`lang::chars_group`](crate::lang::chars_group)).

A *tack-on argument* collects the *fields* written after the other arguments of
a command, such as the `\label` in `\section{Title}\label{sec:a}`. A field is
data that the command reads (see [fields: data a construct
reads](crate::guide::concepts_overview#fields-data-a-construct-reads)). A field
is recognized only after a command that accepts it, as a heading accepts
`\label`. Elsewhere in the text, `\label` is an unknown macro.

The declaration of a command also determines what each of its arguments
contains ([`ArgLayout`](crate::lang::mint::ArgLayout)). The author cannot
change this where the command is used. An argument contains one of the
following:

- *Inline content*, which is the default: text without paragraphs. A blank line
  in such an argument is an error
  ([`ParbreakInInline`](crate::lang::rewrites::blocks::ParbreakInInline),
  `flm.blocks.parbreak-in-inline`) and is read as a single space. A
  block-level element in it, such as a list, is an error too
  ([`BlockInInline`](crate::lang::rewrites::blocks::BlockInInline),
  `flm.blocks.block-in-inline`), and the element is kept where it is written.
- *Blocks*: blank lines separate paragraphs, and a list is a block of its own,
  as in the body of a document. Text written on a single line is one
  paragraph.
- Inline content or blocks, depending on the content: the argument contains
  blocks if it has a blank line or a block-level element in it, and inline
  content otherwise.

A command can also be declared *block-transparent* (see [block-transparent
elements](crate::guide::concepts_overview#block-transparent-elements)). The
content of its arguments is then laid out as if it were written in the
surrounding text: a blank line in an argument is a paragraph break of the
surrounding text, and a list in an argument is a block of the surrounding text.
What the command marks continues across such a paragraph break into the next
paragraph, and the command never becomes a block of its own. Among the standard
features, the commands of the [annotations](#annotations) are
block-transparent.

Some commands are available only inside an argument or the body of a
particular command: for instance, `\item` is available only inside the body of
a list. Such a set of commands is a *scoped package*
([`ScopedPackageDef`](crate::lang::mint::ScopedPackageDef); see [scoped
packages](crate::guide::concepts_overview#scoped-packages)). Outside the
arguments and bodies where its scoped package is available, such a command is
an [unknown macro](#unknown-macros-and-environments), unless another
definition of the same name applies there.

### Key-value arguments and comma-separated arguments

A *key-value argument* is a list of entries between brackets, separated by
commas. An entry is a key, as in `\ref[noprefix]{sec:a}`, or a key with a
value, as in `\section[numbered=false, toc=false]{Title}`. A *comma-separated
argument* is a list of items separated by commas: the citation keys of `\cite`
and the targets of `\ref` are written in this way, as in
`\cite{knuth84,lamport94}`. The command that takes the argument determines
which keys it accepts and what a key without a value means.

The following rules apply to both kinds of list:

- Whitespace and comments are ignored around an entry and around an item. For
  instance, `\cite{knuth84, lamport94}` means the same as
  `\cite{knuth84,lamport94}`.
- An entry that is empty is ignored: `\ref{eq:a,,eq:b}` has two targets.
- A comma inside braces, in the argument of a command or in a formula does not
  separate two entries.
- Braces around several entries make them a single one, whose commas and `=`
  signs are part of the text. For instance, `\item[{a, b}]` gives an item the
  tag `a, b` (see [tags](#tags)).
- When the template of a [user definition](#author-definitions) writes one of
  its ordinary arguments as an item of a list, the content of the argument is one
  item, including its commas. For instance, if `\mycite` has a mandatory argument
  and the template `\cite{#1}`, then `\mycite{knuth84,lamport94}` cites one key,
  `knuth84,lamport94`. To let `\mycite` cite any number of works, declare its
  argument as a comma-separated argument, whose items then become the items of
  `\cite` (see [lists given to a command](#lists-given-to-a-command)).

The following rules apply to a key-value argument only:

- The first `=` of an entry ends the key, and the rest of the entry is the
  value. Like a comma, an `=` inside braces, in the argument of a command or in
  a formula does not count.
- Whitespace and comments are also ignored around `=`. For instance,
  `[numbered = false, toc = false]` means the same as
  `[numbered=false,toc=false]`.
- Write a value that contains a comma or a `]` in braces, as in
  `[alt={A plot, before and after}, width=5cm]`. The braces are not part of the
  value.
- After a value written in braces, only whitespace and comments may precede the
  next comma or the end of the list. Any other content there is reported as the
  error `core.arguments.unexpected-content-after-value`. Enclose the whole value
  in braces, even if only a part of it contains a comma.
- Where a key is written several times, the last entry counts:
  `[width=3cm, width=5cm]` means the same as `[width=5cm]`.
- An entry with a key that the command does not accept is
  reported as the error `flm.key-vals.unknown-key`, and is ignored. The message
  names the command and the keys that it accepts. For instance,
  `\section[tco=false]{Title}` is reported for the key `tco` of `\section`. An
  entry without a key, such as `[=5cm]`, and a key that contains a command are
  reported in the same way.

The following rules apply to a comma-separated argument only:

- An `=` is an ordinary character, which is part of the item wherever it stands:
  `\ref{eq:a=b}` refers to the label `eq:a=b`, and an item can begin with `=`. An
  item is not a key, so no item is reported as an unknown key.
- An argument that is not optional is always written in braces, even if it has a
  single item: a single token does not count, unlike for other mandatory
  arguments.

### Environments

An environment is written `\begin{name}` … `\end{name}`. The arguments of an
environment follow `\begin{name}`, and they are of the same kinds as the
arguments of a macro:

```text
\begin{verbatimcode}[python]
def f(x):
    return {x} + 1
\end{verbatimcode}
```

The declaration of an environment also determines three properties of its body
([`BodyDef`](crate::lang::mint::BodyDef)): whether the body contains blocks or
inline content ([`BodyLayout`](crate::lang::mint::BodyLayout)), the parsing
mode in which the body is read (the body of a display-math environment is read
in math mode), and whether the body is read as raw text, as the body of
`verbatimcode` is.

### Special character sequences

A *special character sequence* is a sequence of characters that is recognized
wherever it is written, without a backslash before it. In LaTeX, `~` is such a
sequence. Macros, environments and special character sequences are the three
*callable kinds* of the language
([`CallableKind`](crate::lang::mint::CallableKind)): the three forms in which
an element can be written.

The standard features offer two special character sequences. `~` is a
non-breaking space everywhere (see [writing a character that means something
else](#writing-a-character-that-means-something-else)). `&` separates the
entries of a row inside `\celldata{…}` (see [tables of
cells](#tables-of-cells)); everywhere else, `&` is an ordinary character. A
[user definition](#author-definitions) can define a special character sequence
of its own.

### Groups

`{…}` groups content. A group is inline content: it is part of the paragraph
around it, and its content is read like any other content. A group does not by
itself change how its content is printed: `three {grouped words} four` prints
as `three grouped words four`. As in an argument that contains inline content,
a blank line inside a group is an error and is read as a single space
(`flm.blocks.parbreak-in-inline`), and a block-level element inside a group is
an error and is kept where it is written (`flm.blocks.block-in-inline`).

### Comments

A comment runs from `%%` to the end of the line. The line break at the end of
the comment and the spaces at the start of the next line belong to the comment.
A comment on a line of its own therefore does not affect the text around it. A
comment written directly after a word joins the word to the next line:
`word%% note` followed by a line `next` prints `wordnext`, while `word %% note`
keeps the space before the comment and prints `word next`. Comments are left
out of every output except the recomposed LaTeX, which writes them back unless
its option
[`drop_comments`](crate::stdlib::backends::latex_recomposed::LatexRecomposedRenderOptions::drop_comments)
is set.

## Paragraphs, blocks and typography

After a document is parsed, FLM divides its content into paragraphs and blocks.
In the same step, FLM collapses whitespace and applies the typographic
substitutions that are switched on, such as the replacement of `--` with an en
dash. By default, all typographic substitutions are switched on (see
[typographic substitutions](#typographic-substitutions)). The
[block-structure pass](crate::lang::rewrites::blocks) of the library performs
this step.

Mathematics, verbatim content and the content of a [character group](#macros),
such as a label, are kept exactly as written: their whitespace is not collapsed,
and no substitution is applied to them.

### Paragraphs

A blank line separates two paragraphs. Inside a paragraph, a single line break
is ordinary whitespace, and each run of spaces, tabs and line breaks becomes one
space. The whitespace at the start and at the end of a paragraph is removed,
including `~` and `\ ` (see [writing a character that means something
else](#writing-a-character-that-means-something-else)). For instance, the text
backend prints the source

```text
Two   words   with   extra spaces,
and a line break inside the paragraph.

A second paragraph. %% this comment ends at the line break
Still the second paragraph.
```

as two paragraphs:

```text
Two words with extra spaces, and a line break inside the paragraph.

A second paragraph. Still the second paragraph.
```

Each element has a *block role*
([`BlockRole`](crate::model::aspects::BlockRole)), which determines how the
element is placed among the paragraphs:

- *Inline content* is part of the paragraph in which it is written. Most
  commands are inline content, such as `\emph{…}` and `\ref{…}`.
- A *block*, such as a list, is not part of any paragraph. It stands on its own
  between the paragraphs.
- A *displayed item*, such as a displayed formula, is part of a paragraph and
  is set on lines of its own (see [displayed items](#displayed-items)).

A block ends the paragraph before it, and the text after the block begins a new
paragraph, even when no blank line separates the text from the block. For
instance, the following source consists of a paragraph, a list, and the
paragraph “In each case, the bound holds.”:

```text
We consider three cases:
\begin{itemize}
\item the first;
\item the second.
\end{itemize}
In each case, the bound holds.
```

In LaTeX, the text written directly after the list would continue the paragraph
before the list.

The blocks of the standard features are the [headings](#headings) (except the
[run-in headings](#run-in-headings)), the [lists](#lists), the [tables of
cells](#tables-of-cells), the [theorems](#theorems) and proofs, the [term
definitions](#defined-terms), the [quotations](#quotations), the
[floats](#floats), the `verbatimcode` environment, a [file that opens with a
heading](#a-file-that-opens-with-a-heading), and an [unknown
environment](#unknown-macros-and-environments). Some elements are blocks only in
certain places. For instance, an image is a block when it is written directly in
the body of a float, and inline content elsewhere. You can declare the block
role of each [user definition](#blocks-and-paragraph-breaks) that you write.

### Displayed items

A *displayed item* is content that is part of a paragraph and is set on lines of
its own, apart from the text before it and the text after it. In the standard
features, the displayed items are the displayed formulas: display mathematics
written `\[…\]` or `$$…$$`, and the six [display-math
environments](#mathematics), such as `equation` and `align*`. A formula written
`\(…\)` or `$…$` is inline content.

A displayed item continues the paragraph in which it is written. Text written
after the item without a blank line belongs to the same paragraph, and a blank
line after the item begins a new paragraph. For instance, the following source
consists of two paragraphs, and the first paragraph contains the formula and the
text before and after it:

```text
The energy of the system is
\begin{equation*}
  E = mc^2,
\end{equation*}
where \(m\) is its mass.

The next paragraph.
```

With the math processor [`math-passthrough`](#mathematics), the text backend
prints:

```text
The energy of the system is
  \begin{equation*}
    E = mc^2,
  \end{equation*}
where \(m\) is its mass.

The next paragraph.
```

The whitespace on both sides of a displayed item is removed, including `~` and
`\ `.

A displayed item is not a block. Therefore, a displayed item may be written
wherever inline content is allowed, for instance in the argument of
`\emph{…}`. You can declare a [user definition](#blocks-and-paragraph-breaks)
as a displayed item.

### Typographic substitutions

FLM replaces the TeX spellings of some characters with the Unicode characters
that they stand for, for instance `---` with an em dash. FLM makes these
substitutions in the text of the document, so that every output contains the
same characters. The substitutions form four families, and all four are on by
default:

| written | becomes | family |
|---|---|---|
| `---`, `--` | `—`, `–` | [`ligature_unicode_dashes`](crate::lang::rewrites::blocks::BlocksConfig::ligature_unicode_dashes) |
| `...` | `…` | [`ligature_unicode_ellipses`](crate::lang::rewrites::blocks::BlocksConfig::ligature_unicode_ellipses) |
| two backticks, `''`, one backtick | `“`, `”`, `‘` | [`ligature_unicode_quotes`](crate::lang::rewrites::blocks::BlocksConfig::ligature_unicode_quotes) |
| `"`, `'` | an opening or a closing quote, decided by position | [`auto_unicode_quotes`](crate::lang::rewrites::blocks::BlocksConfig::auto_unicode_quotes) |

For instance, the text backend prints the source

```text
``Quoted'' text --- an em dash, an en dash -- and an ellipsis...
"Straight quotes" and don't forget the apostrophe.
```

as

```text
“Quoted” text — an em dash, an en dash – and an ellipsis… “Straight quotes” and
don’t forget the apostrophe.
```

A straight quote, `"` or `'`, becomes an opening quote or a closing quote
according to the character before it. It becomes an opening quote where nothing
precedes it, as at the start of a paragraph. It also becomes an opening quote
after a displayed item, after whitespace (including `~` and `\ `), after an
opening bracket and after a dash. It becomes a closing quote everywhere else:
`'hi'` becomes `‘hi’`, and `don't` becomes `don’t`.

A single quote before a digit also becomes an opening quote, so `the '90s`
becomes `the ‘90s`. The exception is a single quote that follows a letter, a
digit or an underscore and precedes two digits and an `s`: `x'90s` becomes
`x’90s`. To write a character that these rules do not produce, type the
character itself, as in `the ’90s`. FLM does not change curly quotes and
other characters typed directly.

The developer of the program that processes the document selects the families
of substitutions that apply, in the configuration of the program
([`BlocksConfig`](crate::lang::rewrites::blocks::BlocksConfig), passed through
[`StdlibConfig::blocks`](crate::stdlib::StdlibConfig::blocks)). With the `flm`
program, the author of a document selects them with the settings of the feature
`blocks`, one setting for each family. For instance, write the following front
matter to switch off the dash substitutions:

```text
---
flm: {features: {blocks: {ligature_unicode_dashes: false}}}
---
```

## Inline formatting

The [`textstyles`](crate::stdlib::features::textstyles) feature provides four
commands that set their argument in a text style:

| written | style |
|---|---|
| `\emph{…}` | emphasis |
| `\textbf{…}` | bold |
| `\textit{…}` | italic |
| `\texttt{…}` | monospace |

Each command takes one mandatory argument, which contains inline content. The
commands are inline content themselves: they are part of the paragraph in which
they are written, and the whitespace around them is kept.

The HTML backend writes the four styles as the elements `<em>`, `<strong>`,
`<i>` and `<code>`. The recomposed LaTeX writes each command back as the LaTeX
macro of the same name. A backend that cannot show a style writes the argument
of the command without the style. The text backend does so for all four styles:
it prints the source

```text
Some \emph{emphasis}, \textbf{bold}, \textit{italic} and \texttt{monospace}.
```

as

```text
Some emphasis, bold, italic and monospace.
```

Inside mathematics, `\textbf`, `\textit` and `\texttt` are commands of the
`math` feature (see [text inside mathematics](#text-inside-mathematics)).

## Headings

The standard features provide five heading commands: `\section`,
`\subsection`, `\subsubsection`, `\paragraph` and `\subparagraph`. Each command
writes a heading of the *heading kind* with the same name. A heading kind is a
type of heading with a *level*: the level is 1 for `section` and 5 for
`subparagraph`. An outer heading has a smaller level than the headings inside
it.

The developer of a program can declare other heading kinds and other heading
commands in the configuration of the
[`headings`](crate::stdlib::features::headings) feature
([`HeadingsConfig`](crate::stdlib::features::headings::HeadingsConfig)). Every
level is valid. For instance, a developer can declare a heading kind `chapter`
at the level 0, above the sections.

By default, the standard features also declare the heading kind `backmatter`,
at the level 1, with no command and no counter: no document writes a heading of
this kind, and a heading of this kind is not numbered. By default, it is the
heading kind of the headings above the lists of xnotes, above the list of
references and above the table of contents (see [the lists of
xnotes](#the-lists-of-xnotes)).

A heading command takes the following arguments, in this order
([`heading_args`](crate::stdlib::features::headings::heading_args)):

1. an optional star, `*`;
2. an optional key-value argument in square brackets (see [the star and the
   key-values](#the-star-and-the-key-values));
3. the title, a mandatory argument;
4. any number of `\label` fields, which give the heading labels for references
   (see [labels and references](#labels-and-references)).

```text
\section{Introduction}\label{sec:intro}

\subsection{Formatting}\label{sec:fmt}

\section*{Unnumbered}

\section[toc=false]{Not in the contents}
```

A heading is a [block](#paragraphs), unless its heading kind is a [run-in
heading](#run-in-headings) kind.

### The star and the key-values

The key-value argument of a heading contains entries of the form `key=value`,
separated by commas. A key written without a value means `key=true`. A heading
accepts three keys:

- `numbered=true|false`: whether the heading is numbered, provided that its
  heading kind is numbered (see [numbered headings](#numbered-headings)). The
  star is equivalent to `numbered=false`: `\section*{T}` and
  `\section[numbered=false]{T}` are the same heading.
- `toc=true|false`: whether the heading is listed in the [table of
  contents](#the-table-of-contents). The star does not change this key:
  `\section*{T}` is listed, and `\section*[toc=false]{T}` is neither numbered
  nor listed.
- `alt={…}`: an *alternative title* of the heading, which is displayed in the
  table of contents in place of the title (see below).

The keys `numbered` and `toc` are `true` by default. The star is applied first,
and then the keys from left to right. A later setting replaces an earlier one.
The developer of a program can declare a heading command with default values
for these keys
([`HeadingCommand`](crate::stdlib::features::headings::HeadingCommand)). These
default values are applied before the star.

In LaTeX, the optional argument of `\section` is a short title. In FLM, write a
short title as the value of the key `alt`, as in
`\section[alt={Short}]{A long title}`.

**The alternative title.** The value of the key `alt` is FLM content, like the
title, as in `\section[alt={Short title}]{A long title with \emph{markup}}`. The
table of contents shows the alternative title in the entry of the heading. The
heading itself shows its full title, and so does a reference to the heading
where the reference shows a title. In the rendered LaTeX, the alternative title
is also used in the running head and in the PDF bookmark (see [headings in the
rendered LaTeX](crate::guide::rendering#headings-in-the-rendered-latex)). With
`alt={}`, the entry of the heading in the table of contents shows only the
number of the heading, or nothing if the heading has no number.

The alternative title is shown away from the heading, so it must be [movable
content](crate::guide::concepts_overview#movable-content): content that contains
nothing tied to one place of the document. Formatting, references, citations
and unnumbered formulas are movable, as in
`\section[alt={Short \emph{title}, after \cite{arxiv:1234.5678}}]{…}`.
A construct of the alternative title that is tied to its place is reported as
the error `flm.movable.tied-to-place`, and the alternative title is used with
the construct as written.

**Errors in the key-value argument.** FLM reports the following problems in the
key-value argument of a heading. In each case, the heading is still written.

- A key other than `numbered`, `toc`, `alt` and `pdfbookmark` is reported as the
  error `flm.key-vals.unknown-key`, as [for any
  command](#key-value-arguments-and-comma-separated-arguments), and the key is
  ignored.
- A value of `numbered` or `toc` other than `true` and `false` is reported as
  the error `flm.heading.bad-value`, and the key is ignored.
- The key `alt` without a value is reported as the error
  `flm.heading.missing-value`, and the key is ignored.
- The key `pdfbookmark` is reserved for the title of a PDF bookmark and is not
  implemented. It is reported as the warning `flm.heading.key-not-implemented`,
  and the key is ignored.

### Numbered headings

By default, headings are not numbered. The developer of the program that
processes the document selects the numbered heading kinds in the configuration
of the `headings` feature
([`HeadingsConfig::numbering`](crate::stdlib::features::headings::HeadingsConfig::numbering)):
no heading kind, which is the default, every heading kind, or the heading kinds
down to a given level. With the `flm` program, the author of a document selects
them with the setting `numbering` of the feature `headings`. For instance, write
the following front matter to number the sections and the subsections, and no
deeper heading:

```text
---
flm: {features: {headings: {numbering: {up-to-depth: 2}}}}
---
```

With the value `all-numbered`, every heading kind is numbered.

The number of a heading is written before its title, followed by a period and a
space, as in `1.2. Details`. Each heading kind has its own format for this text,
`#{number}. ` by default
([`HeadingDecl::title_number_format`](crate::stdlib::features::headings::HeadingDecl::title_number_format)).

By default, the numbers of the standard heading kinds have the following form.
Sections, subsections and subsubsections are numbered with decimal digits. Each
of them is numbered *within* the level above it: its number restarts when the
level above advances, and the number of the level above is written before its
own, as in `1`, `1.2` and `1.2.3`. Paragraphs and subparagraphs are numbered
with letters. The number of a paragraph restarts at each section, subsection and
subsubsection, and does not contain their numbers: `a`, `b`. A subparagraph is
numbered within its paragraph: `a.a`, `a.b`. The developer of a program can
declare another number format and another parent counter for each heading kind
([`HeadingDecl`](crate::stdlib::features::headings::HeadingDecl)). With the
numbering options of a document, a heading kind can also be numbered within
other counters (see [the numbering guide](crate::guide::numbering)).

The headings of each of the heading kinds `section` to `subparagraph` are
counted in a *counter* named after the heading kind: `flm.headings.section`,
`flm.headings.subsection`, and so on up to `flm.headings.subparagraph` (see
[counters and counter
styles](crate::guide::concepts_overview#counters-and-counter-styles)). You use
these names to refer to the counters in the numbering options of a document. The
heading kind `backmatter` has no counter.

A heading written with a star or with `numbered=false` has no number, and it
does not advance the counter of its heading kind. The headings after it continue
from the last number, as in LaTeX. For instance, the text backend prints

```text
\section{First}
\section*{Aside}
\section{Second}
```

as

```text
1. First
========

Aside
=====

2. Second
=========
```

By default, a reference to a numbered heading expands to the section sign `§`
followed by the number of the heading, as in `§ 1.2`. The developer of a
program can replace the sign with a word in the counter style of the heading
kind, such as `flm.headings.style.section` (see [replacing a declared counter
style](crate::guide::numbering#replacing-a-declared-counter-style)). A
reference to a heading without a number expands to the title of the heading
(see [what a reference shows](#what-a-reference-shows)).

A subsection written before the first section has no section number to include
in its own number. Such a subsection is not numbered, and the error
`flm.numbering.parent-uninitialized` is reported. You can change this with the
numbering options of a document. For instance, you can give the counter
`flm.headings.section` the value 0 before the first section, so that such a
subsection is numbered `0.1`. The [numbering guide](crate::guide::numbering)
describes these options.

In the recomposed LaTeX, the numbering configuration of the `headings` feature
has no effect. A heading with a star or with `numbered=false` is written as a
starred LaTeX sectioning command, and LaTeX numbers the other headings according
to the document class.

### Run-in headings

A *run-in heading* is a heading set at the start of the paragraph that it
introduces, on the first line of the paragraph. For instance, if `paragraph` is
a run-in heading kind, the text backend prints

```text
\paragraph{Note} Some content.
```

as

```text
Note. Some content.
```

By default, the text backend writes a period after the title of a run-in
heading. You can change this text with the render option
[`TextRenderOptions::run_in_stop`](crate::stdlib::backends::text::TextRenderOptions::run_in_stop).

The developer of the program that processes the document selects the run-in
heading kinds in the configuration of the `headings` feature
([`HeadingDecl::run_in`](crate::stdlib::features::headings::HeadingDecl::run_in),
or
[`HeadingsConfig::run_in_levels`](crate::stdlib::features::headings::HeadingsConfig::run_in_levels)
by level). By default, no heading kind is a run-in heading kind.

A run-in heading starts a paragraph, and the content that follows the heading
belongs to this paragraph. A run-in heading that no content follows, for
instance one followed by a blank line, forms a paragraph on its own.

In all other respects, a run-in heading is the same as a block heading. It has a
level, it can be numbered, it is listed in the table of contents unless it is
written with `toc=false`, and a reference can refer to it.

### What the text backend prints for a heading

The text backend prints a heading at the *root heading level* as its title with
a line of `=` characters under it. It prints a heading one level deeper as its
title with a line of `-` characters under it. The characters `=` and `-` are the
default. With the render option
[`TextRenderOptions::heading_rules`](crate::stdlib::backends::text::TextRenderOptions::heading_rules)
set to `unicode`, the text backend draws these lines with `═` and `─`. The text
backend prints a deeper heading on one line, as its title after `#` characters
and a space: three `#` characters for a heading two levels below the root
heading level, and one more for each further level. The root heading level is
the render option
[`TextRenderOptions::root_heading_level`](crate::stdlib::backends::text::TextRenderOptions::root_heading_level)
of the text backend, 1 by default, which is the level of a section. For
instance, the text backend prints the four headings of the example under
[headings](#headings) as:

```text
Introduction
============

Formatting
----------

Unnumbered
==========

Not in the contents
===================
```

With the default root heading level, a `\paragraph` is printed as
`#### Title`. The section [the plain-text
backend](crate::guide::rendering#the-plain-text-backend) of the rendering guide
describes the other render options.

### The table of contents

The *table of contents* is a list of the headings of the document, built by the
[`toc`](crate::stdlib::features::toc) feature. An author does not write the
table of contents in the document: FLM has no `\tableofcontents` command.
Instead, the backend that renders the document places the table of contents
before the content of the document, when the table of contents is turned on.

The table of contents is off by default. It is a *piece* named `flm.toc`:
content that a backend places beside the content of the document (see
[pieces](crate::guide::concepts_overview#pieces)). The table of contents is
placed during the render when it is listed in the setting `include` of the
feature `pieces`, or when the compose template of the output requires it. With
the `flm` program, write
`flm: {features: {pieces: {include: [flm.toc]}}}` in the front matter, or
`-O 'pieces.include=[flm.toc]'` on the command line (see [the table of
contents](crate::guide::command_line#the-table-of-contents) in the command-line
guide).

The table of contents lists the headings in document order. A heading is listed
if its level is at most the setting `depth` of the feature `toc`, unless the
heading is written with `toc=false` or its heading kind is declared as never
listed
([`HeadingDecl::skip_toc`](crate::stdlib::features::headings::HeadingDecl::skip_toc)).
With the default depth, 3, the sections, the subsections and the subsubsections
are listed. A starred heading is listed like any other heading. By default, the
headings above the lists of xnotes, above the list of references and above the
table of contents are titles, which are not listed. Where a setting makes such a
heading a heading of the document, it is listed like any heading of its kind
(see [the lists of xnotes](#the-lists-of-xnotes)). The headings of a [file that
opens with a heading](#a-file-that-opens-with-a-heading) are listed where the
file is included. For instance, write the following front matter to list only
the sections and the subsections:

```text
---
flm: {features: {toc: {depth: 2}}}
---
```

Each entry of the table of contents shows the number of the heading, if the
heading has one, followed by the alternative title of the heading if it has one,
and by its title otherwise. The entries are nested by level. For instance, the
entries of the subsections of a section form a list inside the entry of that
section.

**The heading of the table of contents.** By default, the entries stand under
the title `Contents`, on every output except the recomposed LaTeX. The heading
of the table of contents has the four settings of the heading of a list of
xnotes, in the settings of the feature `toc`
([`TocConfig`](crate::stdlib::features::toc::TocConfig)): `heading_title`
(`Contents` by default, `null` for no heading), `heading_kind` (`backmatter` by
default), `heading_labels` and `document_heading` (see [the lists of
xnotes](#the-lists-of-xnotes)). For instance, the following front matter writes
the table of contents under the title `Overview`:

```text
---
flm:
  features:
    pieces: {include: [flm.toc]}
    toc: {heading_title: Overview}
---
```

With `document_heading: true`, the heading of the table of contents is a heading
of the document that comes before the headings of the content. If its heading
kind is numbered, it takes its number before them. The table of contents lists
its own heading like any heading of its kind. The heading is a part of the
document also when the table of contents is not placed in the output, so the
numbers of the other headings are the same in both cases.

Some compose templates of the `flm` program show the entries without the title,
for instance under a label of their own (see [the table of
contents](crate::guide::command_line#the-table-of-contents) in the command-line
guide).

The backends place the table of contents as follows:

- In the HTML output, the table of contents is a `<nav>` element that contains
  its heading and nested lists, and each entry is a link to its heading. With
  the compose template `simple`, the table of contents is placed before the
  content, after the header of the page and the abstract.
- In the text output, the table of contents is printed before the content, after
  the title, the authors, the date and the abstract. Each entry is printed as a
  paragraph of its own at the left margin, so the nesting is visible only
  through the numbers.
- In the rendered LaTeX, the table of contents is written before the content,
  after the title, the authors, the date and the abstract. Each entry links to
  its heading and shows the page number of the heading.
- In the recomposed LaTeX, nothing is written for the table of contents and its
  heading. LaTeX builds its own table of contents where the LaTeX document
  contains `\tableofcontents`. The recomposed LaTeX passes the keys `toc` and
  `alt` of each heading to LaTeX through the LaTeX hook `\flmHeading`. By
  default, this hook lists a starred heading written with `toc=true`, but it
  does not remove an unstarred heading written with `toc=false` from LaTeX's
  table of contents (see [the LaTeX
  hooks](crate::guide::rendering#the-latex-hooks)).

## Labels and references

A *label* identifies a construct of the document, such as a heading or an
equation, so that a reference can refer to it. The author gives a construct a
label with `\label{type:label}`, as in `\label{sec:intro}`, and refers to the
construct with `\ref{sec:intro}`. A place of the document to which a reference
can refer is a *reference point*: for instance a heading, an equation line, a
theorem or a footnote (see [reference points, labels and
anchors](crate::guide::concepts_overview#reference-points-labels-and-anchors)).

The [`refs`](crate::stdlib::features::refs) feature provides two reference
commands:

- `\ref{type:label}` expands to the number of its target, or to the title of
  its target if the target is not numbered (see [what a reference
  shows](#what-a-reference-shows)).
- `\hyperref[type:label]{text}` expands to the text of its second argument.

In the output formats that have links, such as HTML, both commands expand to a
link to their target. The `math` feature provides a third reference command,
`\eqref`, for equations (see [inside a display-math
environment](#inside-a-display-math-environment)).

```text
\section{Introduction}\label{sec:intro}

\subsection{Formatting}\label{sec:fmt}

See \ref{sec:intro} and \ref{sec:fmt}.

Or read \hyperref[sec:fmt]{how to \emph{format} things}.
```

Headings are not numbered by default, so each `\ref` expands to the title of
its heading. The text backend prints this source as follows:

```text
Introduction
============

Formatting
----------

See Introduction and Formatting.

Or read how to format things.
```

### Writing a label

`\label` is a *field* (see [macros](#macros)): data that a construct reads. Write
the `\label` directly after the arguments of the construct, as in
`\section{Introduction}\label{sec:intro}` or
`\begin{theorem}[Title]\label{thm:main}`. The [headings](#headings), the items
of a [list](#lists), the [defined terms](#defined-terms) and the
[theorems](#theorems) accept `\label` in this place. Three constructs accept
`\label` inside them:

- a display-math environment, in each of its lines (see [inside a display-math
  environment](#inside-a-display-math-environment));
- a [float](#floats), in its body;
- `\footnote`, in its optional argument (see [xnotes](#xnotes)).

A construct can have several labels, each written as a `\label` of its own.

The text of a label has the form `type:label`: the *label type*, a colon and the
label itself, as in `sec:intro`. The label type indicates the kind of
construct, such as `sec` for a section or `eq` for an equation. In a reference,
write the label exactly as in the `\label`, except for whitespace: each run of
whitespace, including a line break, counts as one space, and the whitespace
around the label type and around the label is ignored. For instance,
`\ref{sec:a b}` refers to `\label{sec:a  b}`.

Each construct accepts labels of certain label types only. A heading accepts
the label types `sec` and `topic`
([`LABEL_TYPES`](crate::stdlib::features::headings::LABEL_TYPES)), and an
equation line that can be numbered accepts `eq`
([`LABEL_TYPES`](crate::stdlib::features::math::LABEL_TYPES)). The sections on
the other constructs give their label types.

### What a reference shows

`\ref` expands to the first of the following that exists for its target:

1. the number of the target, if the target is numbered;
2. the content of the target, such as the title of a heading;
3. the label, as written in the reference.

Whether a construct is numbered depends on the configuration of the program.
Headings are not numbered by default (see [numbered
headings](#numbered-headings)), so a reference to a heading expands to its
title. Equation lines are numbered by default, so a reference to an equation
expands to a number, as in `Eq. (3)`. The text around the number, here `Eq.`
and the parentheses, is given by the *counter style* of the target: the
description of how the numbers of one kind of construct are written (see [the
numbering guide](crate::guide::numbering)).

If the target has neither a number nor content, for instance a float that has
no number and no caption, the reference is reported as the error
`flm.refs.nothing-to-show`, and it expands to the label as written.

`\hyperref` refers to one label, which must be written in square brackets, and
expands to the text of its second argument
([`hyperref_args`](crate::stdlib::features::refs::hyperref_args)), as in
`\hyperref[sec:fmt]{how to \emph{format} things}`. The text is inline content:
it can contain formatting, mathematics and other references. The label of a
`\hyperref` is resolved like the label of a `\ref`, and the same errors are
reported.

In the recomposed LaTeX, the references are resolved by LaTeX, which also writes
the numbers (see [references and safe
labels](crate::guide::rendering#references-and-safe-labels)).

### The options of `\ref`

`\ref` takes an optional key-value argument before its label
([`ref_args`](crate::stdlib::features::refs::ref_args)). With these options,
the author selects how the number of the target is written. The options have no
effect on a target that is shown by its content or by its label.

- With `noprefix`, the word before the number is left out:
  `\ref[noprefix]{eq:euler}` expands to `(3)` in place of `Eq. (3)`.
- With `S`, the capitalized wording is written, for a reference at the
  beginning of a sentence: `\ref[S]{eq:euler}` expands to `Equation (3)`. If
  the counter style of the target has no capitalized wording, the usual wording
  is written: for a numbered section, `\ref[S]{sec:intro}` expands to `§ 1`,
  like `\ref{sec:intro}`.
- With any other key, the *variant* of the word before the number whose name is
  the key is written. For instance, the counter style of a theorem has the
  variants `lowercase` and `abbreviated`: `\ref[lowercase]{thm:main}` expands
  to `theorem 1`, and `\ref[abbreviated]{thm:main}` expands to `Thm. 1`.

The counter style of the target must have each variant that is named in the
options (see [prefix words and their
variants](crate::guide::numbering#prefix-words-and-their-variants)). A variant
that the counter style does not have is reported as the error
`flm.refs.undeclared-variant`, and the usual wording is written.

### A reference to several targets

A `\ref` can refer to several targets, written with commas between them, as in
`\ref{eq:a,eq:b,eq:c}` (see [comma-separated
arguments](#key-value-arguments-and-comma-separated-arguments)). Each target is
resolved and linked separately, and the reference expands to a list of its
targets:

- The numbered targets come first. The numbers of one counter style are written
  together, after the plural form of the word before the number. By default,
  consecutive numbers are written as a range: `\ref{eq:a,eq:b,eq:c}` expands to
  `Eqs. (1–3)`. The ranges are switched off with the setting
  [`ranges`](crate::stdlib::features::numbering::CounterStyleDecl::ranges) of
  the counter style.
- The other targets follow, in the order in which they are written. Each one is
  shown by its content or by its label.

By default, the items of the list are joined with "and", or, for three items or
more, with commas and ", and". For instance, if the sections are not numbered,
`\ref{eq:a,sec:intro}` expands to `Eq. (1) and Introduction`, and
`\ref{eq:a,thm:main,sec:intro}` expands to
`Eq. (1), Theorem 1, and Introduction`. The joining texts are set with the
setting `join` of the `refs` feature
([`RefsConfig`](crate::stdlib::features::refs::RefsConfig)), for instance to
write "und" in place of "and".

### Anchors

An *anchor* is the identifier of a reference point in the output, to which a
link points. In HTML, the anchor is the `id` attribute of the element of the
reference point, so that a link from another page can point to it, as in
`paper.html#sec-intro` (see [references in
HTML](crate::guide::rendering#references-in-html)). The `refs` feature computes
the anchor of each reference point
([`ANCHORS`](crate::stdlib::features::refs::ANCHORS)):

- A labeled reference point has an anchor made from its first label: the label
  type, a hyphen and the label, as in `sec-intro` for `\label{sec:intro}`. A
  space in the label becomes `_`, and the characters other than ASCII letters,
  digits, `.` and `-` are encoded
  ([`identity_anchor`](crate::stdlib::features::refs::identity_anchor)).
- A heading without a label has an anchor made from its title, after the anchor
  prefix of its heading kind and two hyphens, as in `sec--Introduction`. The
  anchor prefix is `sec` by default
  ([`HeadingDecl::anchor_prefix`](crate::stdlib::features::headings::HeadingDecl::anchor_prefix)).
  If several headings have the same title, the second one has the anchor
  `sec--Introduction-2`, the third one `sec--Introduction-3`, and so on.
- An equation line without a label has an anchor made from its position among
  the equation lines of the document, counting from 1, followed by four
  letters: the eighth line has the anchor `eq--8otbc`. The letters depend only
  on the position. They show that the anchor is not the number of the equation,
  which differs from the position as soon as an unnumbered equation line comes
  before it.
- A theorem or a footnote without a label has an anchor made from its number:
  the second theorem has the anchor `theorem-2`, and the third footnote has the
  anchor `fn-3`. This anchor changes when a theorem or a footnote is added
  before it. A float that is numbered without a label has such an anchor too,
  as in `figure-1`. By default, a float is numbered only when it has a label
  (see [floats](#floats)), and its anchor is then made from the label.

The other reference points, such as list items, have anchors of
similar forms ([`AnchorPolicy`](crate::model::aspects::AnchorPolicy)). An anchor
made from a label depends only on the label, so it does not change when the
rest of the document changes. Give a label to each construct to which other
pages link.

### Errors in labels and references

FLM reports the following problems with labels and references:

- **A reference to an undefined label** is reported as `flm.refs.unresolved`.
  The reference expands to its label, or, for a `\hyperref`, to its text,
  without a link and marked as unresolved. When the document is rendered, this
  is an error by default, and a warning if the render option `unresolved` of the
  `refs` feature is set to `allow`
  ([`RefsRenderOptions`](crate::stdlib::features::refs::RefsRenderOptions)).
  With the `flm` program, write `-O refs.unresolved=allow`. When the document
  is only checked, with the [`check`](crate::stdlib::CHECK_WORKFLOW) workflow
  as in `flm check`, this is always a warning, because a program can supply the
  labels of other documents when it renders the document.
- **A label that is defined twice** is reported as the error
  `flm.refs.duplicate-label`. The label belongs to the construct that comes
  first in the document.
- **A label of a type that the construct does not accept** is reported as the
  error `flm.refs.label-type-not-accepted`. The label is not defined, so a
  reference to it is reported as `flm.refs.unresolved`.
- **A label or a reference target that does not have the form `type:label`** is
  reported as the error `flm.refs.bad-label`. Such a `\label` defines no label,
  and a reference with such a target expands like a reference to an undefined
  label.
- **A reference to a target that has neither a number nor content** is
  reported as the error `flm.refs.nothing-to-show` (see [what a reference
  shows](#what-a-reference-shows)).

## Mathematics

Inline mathematics is written between `\(` and `\)`, and display mathematics
between `\[` and `\]`. If the parsing setting `dollar_math` is on, `$…$` and
`$$…$$` can be written as well (see [how the source is
read](#how-the-source-is-read)). The [`math`](crate::stdlib::features::math)
feature also provides six display-math environments: `equation`, `align`,
`gather` and their starred forms `equation*`, `align*` and `gather*`
([`ENVIRONMENTS`](crate::stdlib::features::math::ENVIRONMENTS)). Display
mathematics is a [displayed item](#displayed-items): it is set on lines of its
own, and it is part of the paragraph in which it is written.

```text
Inline math \(x_1 + \alpha\) and display math \[ \int_0^1 f(x)\,dx = 1 \] in
the same paragraph.

\begin{align*}
  a &= b \\
  c &= d
\end{align*}
```

The `math` feature provides the environments and the commands described in this
section, but it does not process the content of the formulas. The formulas are
processed by the *math processor*: a package that provides the commands that a
formula can contain, checks the formulas and writes them into the output. The
program uses one math processor for the whole document. The library provides
the math processor [`math-passthrough`](crate::math_passthrough). The `flm`
program uses the extension `math-mathjax` by default, and the author of a
document selects another math processor with the key `math` of the front matter
(see [the packages a document
uses](crate::guide::command_line#the-packages-a-document-uses)):

```text
---
flm:
  math: passthrough
---
```

The output samples of this section are printed with `math-passthrough`.

**Mathematics under `math-passthrough`.** A formula can contain any command. A
command that is not defined in math mode, such as `\alpha`, `\frac` or
`\begin{pmatrix}`, is accepted without a diagnostic and written to the output as
written ([`OPAQUE`](crate::math_passthrough::OPAQUE)). In text mode, a command
that is not defined is an error (see [unknown macros and
environments](#unknown-macros-and-environments)), so `\alpha` written outside a
formula is reported. The commands of the other standard features, such as
`\emph` and `\ref`, are defined in text mode only. Inside a formula, they are
not defined, and `math-passthrough` writes them to the output as written. To use
them in a formula, write them in the argument of a text command (see [text
inside mathematics](#text-inside-mathematics)).

The content of a formula reaches the output unchanged: its whitespace is kept,
and the typographic substitutions are not applied. Only the argument of a text
command is processed as text. On an HTML page, MathJax typesets the formulas in
the reader's browser. In the LaTeX outputs, LaTeX typesets them. The text
backend prints the source of each formula, and sets display mathematics on
indented lines of its own:

```text
Inline math \(x_1 + \alpha\) and display math
  \[ \int_0^1 f(x)\,dx = 1 \]
in the same paragraph.

  \begin{align*}
    a &= b \\
    c &= d
  \end{align*}
```

**Mathematics under `math-mathjax`.** A formula can contain only the commands
and environments of the TeX packages of MathJax. Any other command is reported
as an error (see [mathematics processed by
MathJax](crate::guide::command_line#mathematics-processed-by-mathjax)).

**Mathematics without a math processor.** If the program uses no math
processor, for instance with `math: false` in the front matter, each formula is
reported as the error `flm.math.unprocessed`, and its content is written as
text.

### Text inside mathematics

Text inside a formula is written in the argument of a *text command*:

```text
\( x \ge 0 \text{ for every } x \in S \), and \(y = \textbf{2}\).
```

The `math` feature provides twelve text commands in math mode: `\text`,
`\textnormal`, `\textup`, `\textrm`, `\textmd`, `\textbf`, `\textit`,
`\textsl`, `\textsc`, `\textsf`, `\texttt` and `\mbox`
([`COMMANDS`](crate::stdlib::features::math::text::COMMANDS)). In text mode,
`\textbf`, `\textit` and `\texttt` are the [inline formatting
commands](#inline-formatting), and the other text commands are not defined.

The argument of a text command is read in text mode, as inline content. It can
contain formatting commands, references, user definitions and mathematics:

```text
\(x = \text{the value of \ref{sec:intro}, or \(y\)}\)
```

The rules of text mode apply to the argument. Whitespace is collapsed, and the
[typographic substitutions](#typographic-substitutions) are applied. For
instance, `\text{a --- b}` contains an em dash by default. A blank line in the
argument is an error, as in all inline content, and so is a command that is not
defined in text mode, such as `\alpha`. The formula around the argument is not
changed.

### `\ensuremath`

`\ensuremath{…}` marks its argument as mathematics, in text mode and in math
mode, as in LaTeX ([`ensuremath`](crate::stdlib::features::math::ensuremath)):

- In text, `\ensuremath{x^2}` is an inline formula, like `\(x^2\)`. The
  argument must be written in braces.
- Inside a formula, `\ensuremath{…}` stands for its argument:
  `\(a + \ensuremath{b}\)` is the same formula as `\(a + b\)`.

A user definition whose template contains `\ensuremath` therefore produces
mathematics both when it is used in text and when it is used inside a formula.

```text
The value \ensuremath{\alpha + 1} in text, and \(x = \ensuremath{\alpha}\) in a formula.
```

The text backend prints this source as follows:

```text
The value \(\alpha + 1\) in text, and \(x = \alpha\) in a formula.
```

### Inside a display-math environment

The `math` feature provides four commands for the body of the six display-math
environments ([`math::lines`](crate::stdlib::features::math::lines)):

| written | meaning |
|---|---|
| `\\`, `\\[1ex]` | ends an equation line; the optional argument adds vertical space |
| `\label{eq:name}` | gives the line a label |
| `\tag{A}`, `\tag*{A}` | shows `(A)`, or `A` with the star, in place of the number of the line |
| `\nonumber` | leaves the line without a number |

These four commands are available only in the body of the six environments. In
a nested environment, such as a `cases` environment in the body of an `align`
environment, a `\\` belongs to the nested environment and does not end an
equation line.

```text
\begin{align}
  a &= b
  \label{eq:first}\\
  c &= d \nonumber \\[1ex]
  e &= f \tag*{E}
\end{align}

See \ref{eq:first} and \eqref{eq:first}.
```

Under `math-passthrough`, the text backend writes the number of a line as
`\tag*{(1)}` at the end of the line:

```text
  \begin{align}
    a &= b\tag*{(1)}\\
    c &= d \\[1ex]
    e &= f\tag*{E}
  \end{align}

See Eq. (1) and (1).
```

**Equation lines.** The body of the environment is divided into *equation
lines* at each `\\` (see [equation
lines](crate::guide::concepts_overview#equation-lines)). The commands `\label`,
`\tag` and `\nonumber` are fields (see [macros](#macros)): they belong to the
line in which they are written, and they are not part of its formula. Their
position in the line does not matter: `a \label{eq:x} &= b` and
`a &= b \label{eq:x}` give the same label to the same line. A `\label` written
on a source line of its own belongs to the equation line that the next `\\`
ends: in the example above, `eq:first` labels the line `a &= b`. A `\\` at the
end of the body, followed only by whitespace and comments, ends the last line
and does not begin a new one.

The optional argument of `\\` must follow it directly, as in `\\[1ex]`. A `[`
that follows `\\` after a space begins the next line, so that a line can begin
with a bracketed expression.

FLM does not provide the command `\notag` of LaTeX's `amsmath` package. Write
`\nonumber` to leave a line without a number.

**Numbers.** Each equation line is a reference point of its own:
`\ref{eq:first}` refers to the line `a &= b`, and not to the environment. A
line *can be numbered* if its environment is not starred and the line has no
`\nonumber`. Such a line accepts labels of the type `eq`. The lines of the
starred environments and the lines with `\nonumber` cannot be numbered, and
they accept no label.

A line that can be numbered is shown as follows:

- If the line has no `\tag`, it is numbered, and its number is shown at the end
  of the line. A reference to the line expands to its number: `\ref{eq:first}`
  expands to `Eq. (1)`, with a no-break space after `Eq.`.
- If the line has a `\tag`, it shows the tag in place of a number, and it is
  not counted. A reference to the line expands to the content of the tag, such
  as `E` for `\tag*{E}`. The argument of `\tag` is read in text mode, like the
  argument of a text command.

By default, the equations are numbered in one sequence through the document.
With the numbering options of a document, they can be numbered within
sections, as in `(2.13)` (see [the numbering options of a
document](crate::guide::numbering#the-numbering-options-of-a-document)). The
numbering of equations is switched off with the setting `numbered_equations` of
the `math` feature ([`MathConfig`](crate::stdlib::features::math::MathConfig)).

**`\eqref`.** `\eqref{eq:first}` is a reference to one equation line
([`math::eqref`](crate::stdlib::features::math::eqref)). It expands to what
`\ref[noprefix]{eq:first}` expands to: the number of the line in parentheses,
`(1)`, without the word `Eq.`, or the content of the tag of a line with a
`\tag`. The label must have the type `eq`.

**Errors.** FLM reports the following errors in mathematics:

- A line of a display-math environment that contains no mathematics is reported
  by the math processor, as the error `flm.math-passthrough.empty-line` under
  `math-passthrough` ([`EmptyLine`](crate::math_passthrough::check::EmptyLine))
  and as the error `math-mathjax.empty-line` under `math-mathjax`. Whitespace,
  comments, `\label`, `\tag` and `\nonumber` do not count as mathematics.
- A `\label` or a `\tag` on a line that cannot be numbered is reported as the
  error `flm.math.label-without-number`, once for each such command. The label
  is not defined, so a reference to it is reported as `flm.refs.unresolved`.
- An `\eqref` whose label does not have the type `eq` is reported as the error
  `flm.math.eqref-not-an-equation`, and the `\eqref` expands to the label as
  written.

## Lists

A *list* is an environment whose body is a sequence of items, each begun with
`\item`. The [`lists`](crate::stdlib::features::lists) feature provides three
list environments:

- `itemize`, whose items are marked with a bullet;
- `enumerate`, whose items are numbered;
- `description`, whose items are each labeled with a term.

```text
\begin{itemize}
\item Bread.
\item Butter.
\end{itemize}

\begin{enumerate}
\item Mix.
\item Bake.
\end{enumerate}

\begin{description}
\item[Entropy] A measure of disorder.
\item[Energy] What is conserved.
\end{description}
```

The text backend prints:

```text
• Bread.

• Butter.

1. Mix.

2. Bake.

Entropy A measure of disorder.

Energy  What is conserved.
```

The text written beside an item, such as `•`, `2.` or `Entropy` in this output,
is the *item label*. The list environment determines whether the items are
numbered and which item labels they have by default. A program can declare
other list environments
([`ListsConfig`](crate::stdlib::features::lists::ListsConfig)).

The content of an item is everything after its `\item`, up to the next `\item`
or the end of the list. This content consists of blocks, so an item can contain
several paragraphs and other lists. An item can be empty. Each `\item` must be
written directly in the body of the list, and only whitespace and comments can
be written before the first `\item` (see [errors in lists](#errors-in-lists)).

### Nested lists

A list written in an item of another list of the same environment is a *nested
list*. The default item label depends on the depth of the nesting:

| environment | depth 1 | depth 2 | depth 3 |
|---|---|---|---|
| `itemize` | `•` | `-` | `▸` |
| `enumerate` | `1.` | `(i)` | `a-` |

A list at a depth greater than 3 has the item labels of depth 3. Only the lists
of the same environment count for the depth. For instance, an `enumerate` in an
`itemize` in an `enumerate` is at depth 2, and its items are labeled `(i)`,
`(ii)`, as in LaTeX.

A nested list numbers its items from 1, and the enclosing list continues its
own numbering after the nested list.

### Item labels

The key `label` in the optional argument of a list sets the *label template* of
the list, which replaces the default item label. In a label template, `#{name}`
stands for the number of the item in the number format `name`, such as
`arabic`, `alph`, `Alph`, `roman` or `Roman`. The rest of the template is FLM
text, which forms the item label together with the number (see [the template
language shared by
features](crate::guide::concepts_overview#the-template-language-shared-by-features)):

```text
\begin{enumerate}[label=(#{alph})]        %% (a), (b), (c)
\begin{enumerate}[label=Step #{arabic}:]  %% Step 1:, Step 2:
\begin{itemize}[label={--}]               %% a dash beside every item
```

With `label={}`, the items have no item label.

By default, a reference to an item of a numbered list expands to the word
`Item` and the number of the item, which is written through the *reference
template* of the list (see [references to items](#references-to-items)). The
developer of a program can replace the word in the counter style of the list
environment, such as `flm.lists.style.enumerate.1` for the outermost lists of
`enumerate` (see [replacing a declared counter
style](crate::guide::numbering#replacing-a-declared-counter-style)).

The default reference templates of `enumerate` are `#{arabic}`, `(#{roman})` and
`#{alph}`, for the depths 1 to 3. They leave out the full stop and the hyphen of
the default item labels, which do not belong in a sentence: a reference to the
item labeled `2.` expands to `Item 2`.

The key `ref` sets the reference template of a list, as the key `ref` of
LaTeX's `enumitem` package does. If the optional argument sets only `label`,
the label template is also the reference template:

```text
\begin{enumerate}[label=#{arabic}:, ref=#{arabic}]  %% 1:, 2:; \ref gives Item 2
\begin{enumerate}[label=(#{alph})]                  %% (a), (b); \ref gives Item (b)
\begin{enumerate}[ref=(#{alph})]                    %% 1., 2.; \ref gives Item (b)
```

A simple label template can be written in the *short form* of LaTeX's
`enumerate` package: an optional argument that consists only of the characters
`[]().:-+*aAiI1`.

- If the short form contains one of the characters `a`, `A`, `i`, `I` and `1`,
  this character stands for the number of the item, in the number format that
  the character represents. For instance, `[(i)]` means `label=(#{roman})`,
  `[1.]` means `label=#{arabic}.`, and `[a-]` means `label=#{alph}-`. The
  reference template is the short form without the full stops, colons and
  hyphens at its end. For instance, the items of a list `[1.]` are referred to
  as `Item 1`, `Item 2`, and the items of a list `[(i)]` as `Item (i)`,
  `Item (ii)`.
- Otherwise, the short form is a fixed label, which is written beside every
  item, as in `[-]`, `[*]` or `[+]`. A reference to an item expands to this
  label.

A short form can contain only one of the characters `a`, `A`, `i`, `I` and `1`.
Write any other label template with the key `label`, as in
`\begin{itemize}[label={→}]`. A `]` in a label template must be enclosed in
braces, as in `label={[#{arabic}]}`.

Whether the items of a list are numbered depends only on the list environment.
The items of an `enumerate` are numbered even if the label template contains no
number, as in `\begin{enumerate}[label={*}]`. The items of an `itemize` are not
numbered. Therefore, the label template of an `itemize` must not contain a
number, and the key `ref` has no effect there. A `ref` in an `itemize` is
reported as a note and ignored, so that you can change a list from `enumerate`
to `itemize` without changing its optional argument.

### Tags

`\item[…]` gives an item its own item label, its *tag*, which replaces the item
label of the list. The tag is FLM content, as in `\item[\textbf{Note}]`. The
optional argument of `\item` also accepts the key `tag`. Enclose a tag that
contains a comma or an `=` in braces, as in `\item[{a, b}]` or
`\item[tag={x=1}]`. Without the braces, the argument is read as a list of keys:
`\item[a, b]` consists of the keys `a` and `b`, which `\item` does not accept. A
comma or an `=` in the argument of a command or in a formula needs no further
braces, as in `\item[\(x=1\)]`.

In a numbered list, an item with a tag has no number, and the following items
are numbered as if it were absent, as in LaTeX:

```text
\begin{enumerate}
\item[Custom] one
\item two
\item three
\end{enumerate}
```

The items of this list are labeled `Custom`, `1.` and `2.`.

Every item of a `description` list must have a tag, because `description` has
no default item label.

### References to items

A `\label{item:…}` written directly after an `\item`, or after its optional
argument, gives the item a label, as in `\item\label{item:mix}` or
`\item[Custom]\label{item:custom}`. An item accepts only the label type `item`
([`LABEL_TYPES`](crate::stdlib::features::lists::LABEL_TYPES)).

```text
\begin{enumerate}
\item\label{item:mix} Mix.
\item Bake until golden; if in doubt, repeat \ref{item:mix}.
\end{enumerate}
```

`\ref` expands to the following text, depending on the item:

- For an item of a numbered list that has no tag, `\ref` expands to a word,
  `Item` by default, and the number of the item, written through the reference
  template of the list. For instance, `\ref` expands to `Item 2` for the second
  item of an `enumerate`, to `Item (ii)` for the second item of a nested
  `enumerate`, and to `Item (b)` for the second item of a list
  `[label=(#{alph})]`. `\ref[noprefix]` leaves out the word: `(ii)`. By default,
  a reference to several items expands to `Items 1,3`, or to `Items 1–3` for
  three or more consecutive numbers.
- For an item that has a tag, `\ref` expands to the tag.
- For an item of an unnumbered list that has no tag, `\ref` expands to the item
  label, such as `•` for an item of an `itemize`, or `-` for an item of a list
  `[-]`.

### Errors in lists

FLM reports the following problems with lists:

- **Content before the first `\item`** is reported as the error
  `flm.lists.content-before-item`. Whitespace and comments do not count as
  content. In every output except the recomposed LaTeX, the content is written
  as a first item without an item label.
- **An `\item` that is not written directly in the body of a list** is reported
  as the error `flm.lists.item-outside-list`, and expands to nothing. Outside of
  a list, `\item` is an unknown command.
- **An unknown key** in the optional argument of a list or of an `\item` is
  reported as the error `flm.key-vals.unknown-key`, as [for any
  command](#key-value-arguments-and-comma-separated-arguments), and ignored.
- **An optional argument of a list that is not a short form** is reported as the
  error `flm.lists.not-a-label-form` if it contains neither a comma nor an `=`, as
  in `[Step]`. The list has its default item labels.
- **A short form that contains several of the characters `a`, `A`, `i`, `I` and
  `1`** is reported as the error `flm.lists.bad-label-form`, because it can be
  read in several ways. The list has its default item labels.
- **A label template that contains a number, in a list whose items are not
  numbered,** is reported as the error `flm.lists.label-names-number`. The list
  has its default item labels.
- **The key `ref` in a list whose items are not numbered** is reported as the
  note `flm.lists.ref-ignored`.
- **An item without a tag in a `description` list** is reported as the error
  `flm.lists.missing-tag`. The item has no item label.
- **A numbered list in a program without the `numbering` feature** is reported
  as the error `flm.lists.no-numbering`, because only the
  [`numbering`](crate::stdlib::features::numbering) feature computes the numbers
  of the items. The items without a tag have no item label.

These errors, except the one for an unknown key, are reported when a backend
converts the list into its output format (see [backends, lowering, and
outputs](crate::guide::concepts_overview#backends-lowering-and-outputs)). The
[`check`](crate::stdlib::CHECK_WORKFLOW) workflow, as in `flm check`, does not
convert the document into an output format, and therefore does not report them.

## Tables of cells

A *table of cells* is a grid of rows and columns, written with the `cells`
environment of the [`cells`](crate::stdlib::features::cells) feature. The author
fills the table one cell at a time with `\cell`, or one row at a time with
`\celldata`.

By default, a `cells` environment can be written only inside a `table` float
(see [floats](#floats)). With the setting
[`global`](crate::stdlib::features::cells::CellsConfig::global) of the `cells`
feature, the environment can be written wherever a block can be written. With
the `flm` program, write `-O cells.global=true`. Elsewhere, `\begin{cells}` is
reported as an unknown environment.

```text
\begin{table}
\begin{cells}
  \celldata<H>{Name & City}
  \celldata{John & Berlin \\ Anna & Zurich}
\end{cells}
\caption{Who lives where}
\label{table:people}
\end{table}
```

The text backend prints:

```text
Name  City
----  ------
John  Berlin
Anna  Zurich

Table 1: Who lives where
```

### Cells and rows

The body of a `cells` environment is a sequence of the following instructions.
Whitespace, blank lines and comments between the instructions are ignored.

- `\cell<styles>[placement]{content}` adds one cell. The content of the cell
  consists of blocks, so it can contain several paragraphs, lists, footnotes
  and other tables of cells. By default, the cell is placed in the next column
  of the current row.
- `\celldata<styles>[mapping]{data}` adds one cell for each entry of its data.
  The data is written as in LaTeX's `tabular` environment: `&` separates the
  entries of a row, and `\\` ends a row. A `\\` at the end of the data adds no
  empty row. Each row of the data fills one row of the table, from the current
  row and column on. After a `\celldata`, the next cell is placed at the
  beginning of the next row.
- `\\` ends the current row. The next cell is placed at the beginning of the
  next row.
- `\rownames{…}` and `\colnames{…}` give names to the rows and to the columns.
  The argument is a comma-separated list, whose *k*-th entry is the name of row
  or column *k*. An empty entry gives no name, as in `\colnames{name,,city}`. A
  name begins with an ASCII letter and consists of ASCII letters, digits and
  underscores. A name can be written in place of a row or column number,
  anywhere in the table.

Each entry of the data of a `\celldata` is inline content, so an entry cannot
contain a blank line. The whitespace around an entry is removed. An entry that
consists only of a `\cell` is this cell, as in `\celldata{A & \cell<H>{B}}`. The
styles and the placement of this `\cell` take precedence over those of the
`\celldata`. An empty entry adds no cell, and its position remains empty.

Write `\cell`, `\celldata`, `\\`, `\rownames` and `\colnames` directly in the
body of the `cells` environment. `\cell` and `\\` can also be written directly
in the data of a `\celldata`. Write `&` directly in the data of a `\celldata`,
and `\merge` in a placement or a mapping.

### Placements and mappings

Rows and columns are numbered from 1.

The *placement* of a `\cell` is its optional argument, written `[COL]` or
`[ROW;COL]`. `ROW` and `COL` are each one of the following:

- a number or a name;
- `.`, or nothing, for the current row or column;
- `\merge{RANGE}`, for a cell that spans several rows or columns.

For instance, `\cell<H l>[1;\merge{3-4}]{Hi!}` is a left-aligned header cell in
row 1 that spans the columns 3 and 4.

A *range* is written `2-4`, for the rows or columns 2 to 4, or `2+3`, for three
rows or columns starting at 2. In `\merge`, a range can also be a contiguous
union, such as `1,2,3`. A range in `\merge` can leave out its end, as in
`\merge{2-}`. The cell then spans to the last row or column of the complete
table.

The *mapping* of a `\celldata` is its optional argument, written `[COLS]` or
`[ROWS;COLS]`. `COLS` and `ROWS` are each a comma-separated list of numbers,
names, ranges and `\merge{…}`. The columns of `COLS` are assigned to the entries
of each row in order, and the rows of `ROWS` are assigned to the rows of the
data in order. Without `ROWS`, the rows of the data are placed from the current
row on. For instance:

- `\celldata[3,2,1]{A & B & C}` places `A` in column 3, `B` in column 2 and `C`
  in column 1.
- `\celldata[2-5]{A & B & C & D \\ E & F & G & H}` places both rows in the
  columns 2 to 5. A range without an end, as in `\celldata[2-]{…}`, places the
  entries of each row from column 2 on, one column per entry.
- `\celldata[\merge{1,2},\merge{+2};4,6]{A & AA \\ B & BB}` places `A` and `AA`
  in cells that span the rows 1 and 2, in the columns 4 and 6. It places `B`
  and `BB` in cells that span the rows 3 and 4. In a mapping, a range that
  leaves out its start, such as `+2`, starts after the previous range.

### Style tokens

The optional argument `<…>` of `\cell` and of `\celldata` contains *style
tokens*, separated by whitespace. A style token is a name, or a name followed by
a value in braces. Each style token sets a property of the cell
([`CellStyle`](crate::stdlib::features::cells::CellStyle)):

| style token | property of the cell |
|---|---|
| `l`, `c`, `r`, or `align{left}`, `align{center}`, `align{right}` | its alignment |
| `H`, or `head{column}` | it is the header of its column |
| `rH`, or `head{row}` | it is the header of its row |
| `lvert`, `rvert`, or `rule{left}`, `rule{right}`, `rule{above}`, `rule{below}` | a line along that edge of the cell |
| `green`, `blue`, `yellow`, `red` | a light background color, on the HTML page and in LaTeX |

In a `\celldata`, commas separate the style tokens of the entries of a row, and
the last group of tokens applies to the remaining entries. For instance,
`\celldata<H l, H c>{One & Two & Three}` adds three header cells: the first is
left-aligned, and the two others are centered.

A cell can have several style tokens that set its alignment. In this case, the
first of these tokens applies, and the same holds for the tokens that make the
cell a header. The other style tokens all apply. The style tokens of a `\cell`
come before those of its `\celldata`, and therefore take precedence.

A program can declare other style tokens (see [a cell style of your
own](crate::guide::extending#a-cell-style-of-your-own)).

### Errors in tables of cells

FLM reports every mistake in a table of cells as an error. A mistake affects
only a part of the table, and the rest of the table is written as usual. When a
part of the table is left out of the output, a *dropped mark* is placed
immediately before the table. A dropped mark indicates that content was left
out; the text backend prints it as `[dropped: …]` (see
[`lowering::error`](crate::stdlib::backends::lowering::error)).

- **Content in the body outside of a cell** is reported as the error
  `flm.cells.content-outside-cell`. The content is left out, and a dropped mark
  is placed before the table.
- **A cell that covers a position already covered by an earlier cell** is
  reported as the error `flm.cells.overlap`. The later cell is left out, and a
  dropped mark is placed before the table.
- **A placement or a mapping that is not valid** is reported as the error
  `flm.cells.bad-placement`, and ignored.
- **An unknown style token, or a style token with a missing or an invalid
  value,** is reported as the error `flm.cells.unknown-style` or
  `flm.cells.bad-style-value`. The token is ignored, and the other tokens of the
  cell apply.
- **An entry of `\rownames` or `\colnames` that is not valid** is reported as
  the error `flm.cells.bad-names`, and ignored.
- **A command of a table of cells that is not written in its place** is
  reported as the error `flm.cells.outside-table`. A `\cell` expands to its
  content, and a `\celldata` expands to its data as inline content. A `\\`, a
  `&`, a `\rownames`, a `\colnames` or a `\merge` expands to a dropped mark.
- **A table without any cell** is reported as the error `flm.cells.empty`, and
  nothing is written for the table.

These errors are reported when a backend converts the table into its output
format. The `check` workflow does not convert the document into an output
format, and therefore does not report them.

## Xnotes

An *xnote* is a note set apart from the running text, such as a footnote, an
endnote or a side note. Each xnote has an *xnote kind*, such as `footnote`. The
xnotes of one xnote kind are written with the same command, are numbered
together, and are placed in the output in the same way. The
[`xnotes`](crate::stdlib::features::xnotes) feature provides one xnote kind by
default, `footnote`, whose xnotes are written with `\footnote`.

```text
The claim holds in every case.\footnote{Except the empty one, which we exclude by
convention.} The next sentence goes on.

A note with paragraphs.\footnote{The first paragraph of the note.

  The second paragraph, and a list:
  \begin{itemize}\item one \item two\end{itemize}}

A labeled note.\footnote[\label{fn:appendix}]{See the appendix.}

See \ref{fn:appendix}, or \ref[noprefix]{fn:appendix}.
```

A footnote leaves a *mark* in the running text. By default, the mark is the
number of the footnote in superscript, and the footnotes are listed after the
content of the document, under the title `Footnotes`, each next to its mark. On
an HTML page, the mark links to the footnote, and each footnote in the list
links back to its mark. For the first paragraph of this source alone, the text
backend prints:

```text
The claim holds in every case.¹ The next sentence goes on.

Footnotes
=========

¹ Except the empty one, which we exclude by convention.
```

The developer of a program can set another mark and another heading for each
xnote kind ([`XnoteKind`](crate::stdlib::features::xnotes::XnoteKind); see [the
lists of xnotes](#the-lists-of-xnotes)). By default, the `flm` program marks
footnotes with the letters `a`, `b`, `c` in place of numbers (see [the program's
defaults](crate::guide::command_line#the-programs-defaults)).

### Writing an xnote

The mandatory argument of `\footnote` is the content of the xnote. If the
content is written as one run of text, it is inline content. If the content
contains a blank line or a block, such as a list, it consists of paragraphs. A
displayed formula is not a block (see [displayed items](#displayed-items)).
Therefore, content that contains a displayed formula, and no blank line or
block, is inline content.

The optional argument of `\footnote` contains the labels of the xnote, written
`\label{fn:…}`, as many as needed. The labels of an xnote must be written in
this argument, as in `\footnote[\label{fn:a}]{…}`. The labels must have the
label type of the xnote kind, which is `fn` for `footnote`.

An xnote can be written wherever inline content can be written: in a paragraph,
in the title of a heading, in a list item, in the template of a user definition,
or in the argument of a text command inside a formula. `\footnote` is defined in
text mode only. Inside a formula, write it in the argument of a text command,
such as `\text{…}` (see [text inside mathematics](#text-inside-mathematics)).

An xnote can be written inside the content of another xnote. It is then an xnote
like any other: it is numbered in document order and listed with the other
xnotes of its xnote kind. Its mark is placed in the content of the outer xnote.

The whitespace before a footnote, including `~` and `\ `, is removed, so that
the mark directly follows the word before it.

### References to xnotes

A reference to an xnote of a numbered xnote kind expands to the word of the xnote
kind and the number of the xnote. For instance, `\ref{fn:appendix}` expands to
`Footnote 3` in the example above, and `\ref[noprefix]{fn:appendix}` expands to
`3`. A reference to several footnotes expands to `Footnotes 1,2`.

A reference to an xnote of an unnumbered xnote kind expands to the content of
the xnote, if this content is inline content. Otherwise, the reference expands
to the label, and the error `flm.refs.nothing-to-show` is reported.

### Other xnote kinds

A program can declare other xnote kinds
([`XnotesConfig`](crate::stdlib::features::xnotes::XnotesConfig)), for instance
endnotes written `\endnote{…}` and numbered separately from the footnotes, or
unnumbered side notes written `\sidenote{…}`. Each xnote kind is either *listed*
or *in place*
([`XnotePlacement`](crate::stdlib::features::xnotes::XnotePlacement)):

- The xnotes of a listed xnote kind are written as the footnotes are: a mark in
  the running text, and a list of the xnotes after the content of the document,
  under the title of the xnote kind (see [the lists of
  xnotes](#the-lists-of-xnotes)).
- An xnote of an in-place xnote kind is printed in brackets at the place where
  it is written. If its content consists of paragraphs, the xnote is a block of
  its own, which ends the paragraph in which it is written.

### The lists of xnotes

The xnotes of each listed xnote kind are shown in the *list* of that xnote kind.
By default, the lists are placed after the content of the document, in the
order of the xnote kinds, and each list has a heading, the *title* of the list,
such as `Footnotes`. A list has entries only if the document contains xnotes of
its xnote kind.

**Placing the lists in the document.** The command `\printxnotes` places the
lists in the content of the document, at the place where it is written. It is a
command of the document only if the program turns it on; with the `flm`
program, write the setting `print_command` of the feature `xnotes`
([`XnotesConfig::print_command`](crate::stdlib::features::xnotes::XnotesConfig::print_command)):

```text
---
flm: {features: {xnotes: {print_command: true}}}
---
\section{Results}

A claim.\footnote{A note.}

\printxnotes

\section{Appendix}
```

- `\printxnotes` places the list of every listed xnote kind, in the order of the
  xnote kinds.
- `\printxnotes[footnote,endnote]` places the lists of the xnote kinds that its
  optional argument names, separated by commas, in the order written.

A list placed with `\printxnotes` is part of the content of the document, at
the place of the command. It is not placed after the content, and the compose
template of the output does not place it. The list contains every xnote of its
xnote kind in the document, also the xnotes written after the command. An
xnote kind shown in place has no list: `\printxnotes` places nothing for it,
also when its argument names that xnote kind. Without the setting
`print_command`, `\printxnotes` is an unknown command. The recomposed LaTeX
writes no list of xnotes, so it writes nothing for `\printxnotes`.

Written in an xnote of a listed kind, such as a footnote, `\printxnotes` places
the lists in the xnote's entry, in the list of the xnote's kind, where the
content of the xnote is written. Where the list that holds the xnote is not
written, for instance because the template of the output does not place it,
the lists placed in its entries are not written either. With
`document_heading: true`, the heading of such a list is still a heading of the
document at the place of the command, with its number and its line in the
table of contents.

**The heading of a list.** Four settings of each xnote kind define the heading
above its list
([`XnoteKind::heading_title`](crate::stdlib::features::xnotes::XnoteKind::heading_title)
and the three fields that follow it). With the `flm` program, write them under
`xnotes.kinds.<xnote kind>`:

```text
---
flm:
  features:
    xnotes:
      kinds:
        footnote:
          heading_title: Notes
          heading_kind: section
          heading_labels: ['sec:notes']
          document_heading: true
---
```

- `heading_title`: the title of the heading, written in FLM. By default, it is
  the plural word of the xnote kind, such as `Footnotes`. With `null`, the list
  has no heading.
- `heading_kind`: the heading kind of the heading, `backmatter` by default (see
  [headings](#headings)).
- `heading_labels`: the labels of the heading, such as `sec:notes`, of a type
  that the heading kind accepts. None by default.
- `document_heading`: `false` by default.

With `document_heading: false`, the heading is the title of the list. The title
is written above the list, only if the list has entries, at the level of its
heading kind. It has no number and no label, and it is not listed in the table
of contents, whatever its heading kind: the numbering and the listing of a
heading kind apply to a heading of the document alone.

With `document_heading: true`, the heading is a *heading of the document* of its
heading kind, at the place of the list. It is numbered and listed in the table
of contents as any heading of its kind is, and a reference to one of its labels
refers to it. It is written also above a list without entries. With these
settings, the heading `Notes` is a section, and `\ref{sec:notes}` refers to it.
Placed with `\printxnotes` as in the first example, with numbered sections, it
receives the number after the section `Results`, and the section `Appendix`
the number after it.

The headings of the lists of xnotes, of the list of references (see [citation
entries and the list of
references](#citation-entries-and-the-list-of-references)) and of the table of
contents (see [the table of contents](#the-table-of-contents)) are of the
heading kind `backmatter` by default. A setting of this heading kind therefore
changes all of them at once. For instance, the following front matter writes
them at the level 2:

```text
---
flm: {features: {headings: {headings: {backmatter: {level: 2}}}}}
---
```

### Errors in xnotes

FLM reports the following problems with xnotes:

- **Content other than `\label` commands in the optional argument of an xnote**
  is reported as the error `flm.xnotes.bad-label-argument`, and ignored.
  Whitespace and comments are allowed there. The labels in the argument still
  label the xnote.
- **A label whose type is not the label type of the xnote kind** is reported as
  the error `flm.refs.label-type-not-accepted`, and does not label the xnote.
- **An xnote without content** is reported as the warning `flm.xnotes.empty`.
  Content that consists only of whitespace (including `~` and `\ `) and comments
  counts as empty. The xnote is written as usual.
- **A numbered xnote kind in a program without the `numbering` feature** is
  reported as the error `flm.xnotes.no-numbering`, once for each xnote kind.
  The xnotes have no number, and a reference to an xnote expands to its label.
- **A name in the argument of `\printxnotes` that is not the name of an xnote
  kind** is reported as the error `flm.xnotes.unknown-kind`. The command places
  the lists of its other names.
- **A list placed a second time** by a later `\printxnotes` is reported as the
  error `flm.pieces.shown-twice`. The later command places its other lists.
- **`\printxnotes` that places a list inside content that the list holds** is
  reported as the error `flm.xnotes.list-inside-note`, because the list would
  contain itself. The list of an xnote kind holds the content of the kind's
  xnotes, and through them every list that they place: the command may not
  place the list in an xnote of the kind, nor in an xnote of another kind whose
  list the list holds. The content of an xnote of a listed kind written inside
  another xnote is held by the list of its own kind alone:
  `\endnote{\footnote{\printxnotes[endnote]}}` is no error, since the list of
  endnotes holds only the mark of the footnote. A footnote that places the list
  of endnotes and an endnote that places the list of footnotes are two errors,
  one at each command, and each error names the kinds concerned. The list that
  such a command places is placed nowhere. With `document_heading: true`, the heading
  of the list is still a heading of the document at the place of the command:
  it takes its number and its line in the table of contents there. This error
  is reported when the document is rendered; the `check`
  workflow (that of `flm check` without `-p`) does not report it, and neither
  does the recomposed LaTeX, which writes no list.
- **A setting of the heading of a list that the program cannot apply**, in an
  xnote kind, in the feature `citations` or in the feature `toc` (the heading of
  the table of contents), is reported with the path of the setting, such as
  `xnotes.kinds.footnote.heading_kind`, and the document is not processed: a
  heading kind that does not exist, labels without `document_heading: true`, a
  label that does not have the form `type:label`, and a label of a type that the
  heading kind does not accept.

## Hyperlinks

The [`href`](crate::stdlib::features::href) feature provides three commands
that insert a link to an *address* outside the document, such as a web page or
an email address:

| written | links to | link text |
|---|---|---|
| `\href{https://example.com}{Click here}` | `https://example.com` | `Click here` |
| `\url{https://example.com/}` | `https://example.com/` | `example.com` |
| `\email{someone@example.com}` | `mailto:someone@example.com` | `someone@example.com` |

The three commands can be written only in text mode.

### The address

The first argument of each command is the address. The characters `%`, `#`,
`~`, `_` and `\` are ordinary characters in an address. For instance,
`\url{https://example.com/a%20b#top}` links to the address
`https://example.com/a%20b#top`. Braces in an address must be balanced, and
they are part of the address. FLM does not change an address.

By default, the HTML output accepts an address with no scheme, or with one of
the schemes `http`, `https`, `mailto`, `ftp` and `tel`. The program that
renders the document can allow other schemes
([`HtmlAllowedUrlSchemes`](crate::stdlib::backends::html::HtmlAllowedUrlSchemes));
the document cannot. For an address with another scheme, such as `javascript:`,
the error `flm.html.refused-address` is reported, and the link text is written
without a link (see [hyperlinks in
HTML](crate::guide::rendering#hyperlinks-in-html)).

### Link text

The link text of `\href` is its second argument, which is inline content. The
link text of `\url` and `\email` is the address, without a leading `http://`,
`https://` or `mailto:`, and without the characters `/`, `#` and `?` at its end.
For instance, the link text of `\url{https://example.com/?#}` is `example.com`.

By default, the text backend prints the address after the link text, between
angle brackets, as in `Click here <https://example.com>`. It does not print the
address after the link text of `\url` and `\email`, which already contains the
address. The program that renders the document can change this with the render
options [`link_addresses`](crate::stdlib::backends::text::TextRenderOptions::link_addresses)
and
[`link_addresses_when_shown`](crate::stdlib::backends::text::TextRenderOptions::link_addresses_when_shown).

### Addresses in user definitions

In the template of a [user definition](#author-definitions), a placeholder in an
address is replaced by the characters of the argument, and a literal `#` is
written `##`, as everywhere in a template. For instance, consider a user
definition `\doi` with one argument and the template
`\href{https://doi.org/#1}{#1}`. The source `\doi{10.1000/xyz}` then expands to
`\href{https://doi.org/10.1000/xyz}{10.1000/xyz}`.

The argument that is placed into an address must be plain text. Otherwise, the
error `flm.href.address-not-characters` is reported, and the link text is
written without a link.

Under the default settings, a lone `%` in an ordinary argument is an error (see
[how the source is read](#how-the-source-is-read)). For an address that contains `%`, as in `%20`,
declare the argument of the user definition as a verbatim argument
([`ArgStdKind::Verbatim`](crate::lang::mint::ArgStdKind::Verbatim)), in which
`%` is an ordinary character.

## Citations

A *citation* refers to a work, such as an article or a book, by its *citation
key*. The [`citations`](crate::stdlib::features::citations) feature provides two
commands: `\cite` writes a *citation mark* after a word, and `\R` writes a
citation as a noun of the sentence. Each cited work receives a number, in the
order in which the document first cites it. A citation mark contains the numbers
of the cited works, and each number links to the entry of the work in the list
of references, which follows the content of the document.

```text
Codes of this family are well studied \cite{knuth84,lamport94}. The bound is
tight \cite[Thm 4]{knuth84}\cite{shor95}. As \R\cite{lamport94} shows, and as
\R[S]\cite{knuth84,shor95} confirm, the proof is short (see, for instance,
\R[I]\cite{shor95}).
```

The text backend prints:

```text
Codes of this family are well studied [1,2]. The bound is tight [3][1; Thm 4].
As ref. [2] shows, and as Refs. [1,3] confirm, the proof is short (see, for
instance, [3]).
```

The document contains only the citation keys. The program that processes the
document provides the *citation entry* of each cited work, that is, the text
that the list of references contains for the work, such as `Knuth, The Art of
Computer Programming, 1984` (see [citation entries and the list of
references](#citation-entries-and-the-list-of-references)).

`\cite` and `\R` are defined in text mode only. Inside a formula, write them in
the argument of a text command, such as `\text{…}` (see [text inside
mathematics](#text-inside-mathematics)).

### Citation keys and notes

The mandatory argument of `\cite` contains one or more citation keys, separated
by commas, as in `\cite{knuth84,lamport94}` (see [comma-separated
arguments](#key-value-arguments-and-comma-separated-arguments)).

FLM gives no meaning to a citation key: the program that processes the document
decides which work a key refers to. With the `flm` program, the part of a key
before its first colon, its *prefix*, gives the type of the key. By default, the
`flm` program accepts six key types (see
[citations](crate::guide::command_line#citations) in the command-line guide):

- A key of the type `arxiv:`, `doi:`, `hexagon:`, `github:` or `bib:` contains an
  identifier after the prefix: an arXiv identifier, a DOI, a
  [Hexagon](https://hexagonmath.org/) identifier, a GitHub repository, or the name
  of a record in a bibliography file, as in `arxiv:1211.1037`,
  `doi:10.1038/ncomms8669`, `hexagon:2612.04971`, `github:phfaist/flm` or
  `bib:knuth84`. The [typographic substitutions](#typographic-substitutions) do
  not apply to the identifier, and each run of whitespace in it counts as one
  space.
- A key of the type `manual:` contains the citation entry itself, written in
  FLM, as in `\cite{manual:{A. Author, \emph{Some title}, 2024}}`. A comma
  inside braces or inside a formula is part of the key.

Two keys can refer to the same work, for instance `arXiv:1211.1037` and
`arxiv:1211.1037`. Such keys share one number and one citation entry.

The optional argument of `\cite` is a *note*, which is written after the
numbers: `\cite[Thm 4]{knuth84}` expands to `[1; Thm 4]`. The note applies to
every key of the call, so `\cite[Thm 4]{a,b}` expands to `[1,2; Thm 4]`.

### Citation marks

Several `\cite` calls that are written directly one after another expand to one
citation mark. Only whitespace, a single line break and comments may separate
these calls. A paragraph break, `~`, `\ ` or any other content between two calls
separates two citation marks.

A citation mark contains groups of numbers:

- The keys without a note come first, in one group. Their numbers are sorted.
  By default, three or more consecutive numbers are written as a range (see
  [the form of citation marks](#the-form-of-citation-marks)).
- Each note follows in a group of its own, with the numbers of its keys. The
  groups are written in the order in which the notes first appear. Two notes
  that differ only in whitespace count as the same note.
- A cited work appears only once in a group, even if the group cites it twice.

For instance, if `a`, `b`, `c`, `d` and `e` are cited in this order earlier in
the document, `\cite{c,b}\cite[Thm 4]{a}\cite{d}\cite[Thm 4]{e}` expands to
`[2–4][1,5; Thm 4]`.

A `\cite` attaches its citation mark to the word before it. It removes the
whitespace before it, including `~` and `\ `, and writes a no-break space before
the citation mark. Therefore, `text \cite{a}`, `text\cite{a}` and
`text~\cite{a}` expand to the same output. `\cite` writes this space wherever it
is written, also at the start of a paragraph or after an opening parenthesis.
Where the citation mark does not follow a word, write `\R[I]\cite{…}` (see
below): `(\R[I]\cite{a})` expands to `([1])`.

### Citations as nouns

`\R` writes a citation as a noun of the sentence, as in
`As \R\cite{lamport94} shows`. `\R` must be immediately followed by `\cite`, as
in `\R\cite{a}` or
`\R[S]\cite{a,b}`. Further `\cite` calls can follow, as in any citation mark:
`\R\cite{a}\cite{b}` expands to `refs. [1,2]`.

`\R` writes a word and a no-break space before the citation mark. By default,
the word is `ref.` if the citation mark contains one work, as in `ref. [1]`, and
`refs.` if it contains several works, as in `refs. [1,2]`. The optional argument
of `\R` contains flags that change the word:

- With the flag `S`, the word is capitalized, for a citation at the start of a
  sentence: `\R[S]\cite{a}` expands to `Ref. [1]`.
- With the flag `I`, no word is written: `\R[I]\cite{a}` expands to `[1]`.

`\R` keeps the whitespace before it, as an ordinary word does.

### The form of citation marks

The program selects one of two forms of citation marks
([`MarkForm`](crate::stdlib::features::citations::MarkForm), set in the field
`mark` of
[`CitationsConfig`](crate::stdlib::features::citations::CitationsConfig)):

- In the *bracketed* form, which is the default, the numbers are written
  between brackets, as in all the examples above.
- In the *superscript* form, the numbers of a `\cite` are raised and written
  without brackets, and no space is written before them, as in `text¹,²`. The
  numbers of an `\R` are not raised, and are written without brackets, as in
  `refs. 1,2`. The entries of the list of references are labeled `1`, `2`, and
  so on.

The brackets, the words that `\R` writes, the texts between the numbers and the
use of ranges are defined by the *counter style* of the citations, which the
program can change in the field `style` of
[`CitationsConfig`](crate::stdlib::features::citations::CitationsConfig) (see
[counters and counter
styles](crate::guide::concepts_overview#counters-and-counter-styles)).

### Citation entries and the list of references

The program provides the citation entries through *citation providers*
([`CitationProvider`](crate::stdlib::features::citations::CitationProvider)).
The `flm` program chooses the source of a citation entry by the prefix of the
key, such as `arxiv:`, `doi:` or `bib:` (see
[citations](crate::guide::command_line#citations) in the command-line guide).

After the content of the document, the cited works are listed in the order of
their numbers, under a heading that is `References` by default
([`CitationsConfig::heading_title`](crate::stdlib::features::citations::CitationsConfig::heading_title)).
Each entry is labeled with its number. If the document has footnotes, the list
of references follows the list of footnotes. For instance, for a document that
cites two works, the text backend prints:

```text
References
==========

[1] Knuth, The Art of Computer Programming, 1984

[2] Lamport, 1994
```

The heading of the list of references has the four settings of the heading of a
list of xnotes, in the settings of the feature `citations`: `heading_title`
(`References` by default), `heading_kind` (`backmatter` by default),
`heading_labels` and `document_heading` (see [the lists of
xnotes](#the-lists-of-xnotes)). For instance, the following front matter makes
the heading `References` a section of the document, listed in the table of
contents, which `\ref{sec:refs}` refers to:

```text
---
flm:
  features:
    citations:
      heading_kind: section
      heading_labels: ['sec:refs']
      document_heading: true
---
```

The command `\printbibliography`, which takes no argument, places the list of
references in the content of the document, at the place where it is written. It
is a command of the document only if the program turns it on; with the `flm`
program, write `flm: {features: {citations: {print_command: true}}}`
([`CitationsConfig::print_command`](crate::stdlib::features::citations::CitationsConfig::print_command)).
The list placed this way is not placed after the content, and the compose
template of the output does not place it. It contains every work that the
document cites, also the works cited after the command. A heading of the
document above the list takes its number at the place of the command: written
before an appendix, the section `References` of the example above receives the
number before the appendix's. Without the setting `print_command`,
`\printbibliography` is an unknown command. With the in-place placement (below),
`\printbibliography` places nothing. The recomposed LaTeX writes no list of
references, so it writes nothing for `\printbibliography`. Written in an xnote
of a listed kind, such as a footnote, `\printbibliography` places the list in
the xnote's entry, in the list of the xnote's kind; where the list that holds
the xnote is not written, the list of references is not written either.

The program can also place the citation entries in the citation marks
([`CitationPlacement`](crate::stdlib::features::citations::CitationPlacement),
set in the field `placement` of `CitationsConfig`). With this *in-place*
placement, a citation mark contains one bracketed group for each key, in the
order written. Each group contains the citation entry, followed by the note of
the key if there is one: `\cite{a}\cite[Thm 4]{b}` expands to
`[Knuth, 1984][Lamport, 1994; Thm 4]`. No list of references is written, and
the citation marks contain no links. `\cite` writes its no-break space and `\R`
writes its word as usual. The form of citation marks has no effect with the
in-place placement.

### Errors in citations

FLM reports the following problems with citations. In some cases, a *dropped
mark* is written in place of the content that is left out; the text backend
prints it as `[dropped: …]`.

- **A `\cite` without a citation key** is reported as the error
  `flm.citations.no-key`. An argument that contains only commas and whitespace
  counts as empty. If no call of a citation mark contains a key, the citation
  mark is a dropped mark. Otherwise, the `\cite` without a key adds no number to
  the citation mark.
- **An `\R` that is not immediately followed by `\cite`** is reported as the
  error `flm.citations.no-citation`, and expands to a dropped mark.
- **An unknown flag of `\R`** is reported as the error
  `flm.citations.unknown-flag`, and is ignored. The flags are `S` and `I`.
- **A cited key without a citation entry** is reported as the error
  `flm.citations.no-entry`. The key keeps its number and its citation marks,
  and its entry in the list of references is a dropped mark, printed as
  `[dropped: bibliography entry]` on the text output. With the in-place
  placement, the dropped mark is written in the citation mark.
- **A citation entry that contains a citation**, or that contains a paragraph
  break or a block, is reported as the error `flm.citations.entry-cites` or
  `flm.citations.entry-not-inline`. A citation entry must be inline content
  without `\cite` and `\R`, as in `D. Knuth, \emph{The TeXbook}, 1984`. The
  entry is refused, and the key has no citation entry.
- **A citation provider that fails to retrieve the citation entry of a key** is
  reported as the error `flm.citations.provider-failed`, and the key has no
  citation entry.
- **A document that cites works in a program without citation providers** is
  reported once as the error `flm.citations.no-provider`. The works are
  numbered as usual, and no key has a citation entry.
- **A second `\printbibliography`** is reported as the error
  `flm.pieces.shown-twice`, and places nothing: the list of references is placed
  once, by the first command.

## Defined terms

A *term definition* explains a word or a phrase, the *term*, in a block of its
own. A *term link* links to the term definition of a term from any place in the
document. The [`defterm`](crate::stdlib::features::defterm) feature provides the
environment `defterm`, which writes a term definition, and the command `\term`,
which writes a term link.

```text
\begin{defterm}{Markov chain}\label{topic:markov}\aliasterm{Markov chains}
  A random process whose next state depends on its present state alone.
\end{defterm}

Every \term{Markov chain} forgets its past, as all \term{Markov chains} do;
\term[Markov chain]{such a process} does too. See \ref{topic:markov}.
```

The text backend prints:

```text
Markov chain: A random process whose next state depends on its present state
alone.

Every Markov chain forgets its past, as all Markov chains do; such a process
does too. See Markov chain.
```

### Writing a term definition

The argument of the `defterm` environment is the term. The term is inline
content and can contain markup, as in `\(\alpha\)-decay` or
`\emph{Markov} chain`. The body of the environment contains the explanation of
the term, as paragraphs and blocks.

The first paragraph of a term definition begins with a *lead-in*. By default,
the lead-in is the term followed by a colon. The program can configure another
lead-in, or none
([`DeftermConfig`](crate::stdlib::features::defterm::DeftermConfig)).

After the argument, you can write two commands, in any order and each as often
as needed:

- With `\label{…}`, you give the term definition a label of the type `term` or
  `topic`. A reference to the term definition, with `\ref` or `\hyperref`,
  expands to the term.
- With `\aliasterm{…}`, you declare an *alias*: another form of the term, such
  as a plural. A term link that is written with an alias finds the term
  definition.

A term definition is a block. Term definitions can be nested.

### Term links

`\term{Markov chain}` links to the term definition of the term `Markov chain`,
and expands to the text `Markov chain`. If the text of the link differs from the
term, write the term in the optional argument:
`\term[Markov chain]{such a process}` links to the term definition of
`Markov chain`, and expands to `such a process`.

A term link finds a term definition only if the term is written exactly as in
the term definition or in one of its aliases. Markup and letter case count, and
each run of whitespace counts as one space. For instance, `\term{Entropy}` finds
the term definition of `Entropy`, but not the term definition of `entropy`.
Declare each other form of a term with `\aliasterm`.

Inside the term definition of its own term, a term link expands to its text,
without a link.

A term link can be written wherever inline content can be written, including
the title of a heading.

### Errors in defined terms

FLM reports the following problems with defined terms:

- **A term link that finds no term definition** is reported as an unresolved
  reference, the error `flm.refs.unresolved`. The term link expands to its
  text, without a link.
- **Two term definitions of the same term** are reported as a duplicate label,
  the error `flm.refs.duplicate-label`. The term links find the first of the two
  term definitions.
- **An empty term**, in a term definition or in a term link, is reported as the
  error `flm.defterm.empty-term`. A term that contains only whitespace and
  comments counts as empty. The term definition is written as usual, and the
  term link expands to its text.

## Theorems

The [`theorems`](crate::stdlib::features::theorems) feature provides the
*theorem environments*: environments for the statements of mathematical writing,
such as theorems, lemmas and definitions, and the environment `proof`.

```text
\begin{theorem}[My theorem]\label{thm:sqrt2}
  The square root of two is irrational.
\end{theorem}

\begin{proof}[*thm:sqrt2]
  We argue by contradiction.
\end{proof}

By \ref{thm:sqrt2}, no fraction squares to two.
```

The text backend prints:

```text
Theorem 1 (My theorem). The square root of two is irrational.

Proof (Theorem 1). We argue by contradiction. □

By Theorem 1, no fraction squares to two.
```

### Theorem kinds

Each theorem environment is a *theorem kind*. By default, there are eight
theorem kinds:

- `theorem`, `proposition`, `lemma`, `corollary`, `conjecture`, `definition`
  and `remark` are numbered. They share one sequence of numbers: a theorem, a
  lemma and a definition written in this order are numbered 1, 2 and 3.
- `proof` is not numbered, and ends with the mark `□`.

The program can declare other theorem kinds, such as `exercise`, or remove some
([`TheoremsConfig`](crate::stdlib::features::theorems::TheoremsConfig)).

A theorem begins with a heading, which is set at the start of its first
paragraph. By default, the heading contains the word of the theorem kind and the
number of the theorem, followed by the title in parentheses if the theorem has a
title, as in `Lemma 4 (Key lemma).`. The heading of a proof contains the word
`Proof`, and can refer to the statement that the proof proves (see [proofs and
back-references](#proofs-and-back-references)). The program can change how the
headings are written, for instance to `Proof of Lemma 4`.

The numbers follow the numbering settings of the document. For instance, in a
document that numbers theorems within sections, the heading of a lemma and every
reference to it read `Lemma 2.3` (see [the numbering
guide](crate::guide::numbering)).

### Writing a theorem

The optional argument of a theorem environment is the title of the theorem,
which is inline content, as in `\begin{lemma}[Key lemma]`. After the title, you
can write two commands, in any order:

- With `\label{…}`, as often as needed, you give the theorem a label. By
  default, a theorem accepts the label types `thm`, `prop`, `cor`, `lem`,
  `rem`, `def`, `dfn`, `x` and `topic`
  ([`TheoremsConfig::label_types`](crate::stdlib::features::theorems::TheoremsConfig::label_types)).
  A proof accepts no label.
- With `\noproofref`, you declare that the document gives no proof of the
  theorem (see [errors in theorems](#errors-in-theorems)).

The body of a theorem contains paragraphs and blocks. A theorem is a block.

A reference to a theorem expands to the word of its theorem kind and its number:
`\ref{lem:x}` expands to `Lemma 4`, and `\ref{lem:x,lem:y}` expands to
`Lemmas 4 and 5`. `\ref[lowercase]{lem:x}` expands to `lemma 4`, and
`\ref[abbreviated]{lem:x}` expands to `Lem. 4` (see [the options of
`\ref`](#the-options-of-ref)).

### Proofs and back-references

A proof refers to the statement that it proves with a *back-reference*: a star
followed by the label of the statement, written as the title of the proof. For
instance, `\begin{proof}[*lem:x]` refers to the statement with the label
`lem:x`. The heading of this proof reads `Proof (Lemma 4).`, and `Lemma 4` links
to the lemma. A back-reference with two stars, as in `\begin{proof}[**lem:x]`,
also refers to the statement, but the heading of the proof reads `Proof.`
alone.

A proof title that does not begin with a star is an ordinary title. In the
titles of the other theorem kinds, a star is an ordinary character.

### Errors in theorems

FLM reports the following problems with theorems:

- **A theorem without a proof** is reported as the warning
  `flm.theorems.missing-proof`. This warning applies to the theorem kinds that
  expect a proof, by default `theorem`, `proposition`, `lemma` and `corollary`.
  A theorem of these kinds must be referred to by the back-reference of a proof,
  or carry `\noproofref`, as in `\begin{lemma}\label{lem:x}\noproofref`. The
  output is not affected.
- **A proof title that begins with a star but is not a valid back-reference** is
  reported as the error `flm.theorems.bad-relation-ref`. A back-reference
  consists of one or two stars followed by a label, as in `[*lem:x]` or
  `[**lem:x]`. The title is written as it is typed, and the proof refers to no
  statement.
- **A back-reference to a label that is not defined in the document** is
  reported as an unresolved reference, the error `flm.refs.unresolved`. The
  heading of the proof shows the label.
- **A label that the theorem does not accept**, including any label on a proof,
  is reported as the error `flm.refs.label-type-not-accepted`, and does not
  label the theorem.

## Quotations

A *quotation* is a block that is set apart from the text around it, such as a
quoted passage, a poem or an address. The
[`quote`](crate::stdlib::features::quote) feature provides three environments
for quotations: `quote`, `blockquote` and `address`.

```text
\begin{quote}
  \text{To be or not to be.}
  \attributed{Shakespeare}
\end{quote}

\begin{address}
123 Main St\\
City, ST 12345
\end{address}
```

The text backend prints:

```text
To be or not to be.

Shakespeare

123 Main St
City, ST 12345
```

### Quotation sections

The content of a quotation consists of *quotation sections*. Each quotation
section is written with one of four *section commands*:

- `\text{…}` contains a quoted passage, which is one paragraph.
- `\lines{…}` contains lines, such as the lines of a poem, separated by `\\`
  (see [lines and indentation](#lines-and-indentation)).
- `\attributed{…}` contains the attribution, such as the author or the source of
  the quotation.
- `\block{…}` contains paragraphs and blocks, such as lists.

The quotation sections are written to the output in the order of the source.
Whitespace and comments between them have no effect.

Each environment accepts different content:

- In the body of `quote`, all content must be written in the section commands.
- The body of `blockquote` is read as one `\block{…}` section, which contains
  paragraphs and blocks.
- The body of `address` is read as one `\lines{…}` section.

The section commands are defined only in the body of an environment that accepts
them, which is `quote` by default, and only in text mode. In the body of
`blockquote` and `address`, they are unknown commands. Inside a formula,
`\text{…}` is the text command of mathematics (see [text inside
mathematics](#text-inside-mathematics)).

A quotation is a block. A quotation can contain another quotation, in a
`\block{…}` section or in the body of `blockquote`.

### Lines and indentation

A *lines section* is the argument of `\lines` or the body of `address`. In a
lines section, each `\\` ends a line. Each `\indent` at the start of a line
indents the line by one tab, and `\indent\indent` indents it by two tabs. Each
backend sets the width of a tab. By default, the text backend indents by four
spaces per tab
([`TextRenderOptions::tab_width`](crate::stdlib::backends::text::TextRenderOptions::tab_width)).
The whitespace at the start and at the end of each line is removed, including
`~` and `\ `. `\\` and `\indent` are defined only in a lines section.

```text
\begin{quote}
  \lines{Shall I compare thee to a summer's day?\\
  \indent Thou art more lovely and more temperate.}
  \attributed{Shakespeare, Sonnet 18}
\end{quote}
```

The text backend prints:

```text
Shall I compare thee to a summer’s day?
    Thou art more lovely and more temperate.

Shakespeare, Sonnet 18
```

### Other quote environments

The program can declare other environments for quotations
([`QuoteConfig`](crate::stdlib::features::quote::QuoteConfig)). For each
environment, the program declares which section commands its body accepts. The
program also declares whether content outside these commands is allowed in
the body, and which kind of quotation section this content forms. For
instance, a program can declare an environment `epigraph` that accepts only
`\text` and `\attributed`.

### Errors in quotations

FLM reports the following problems with quotations:

- **Content outside the section commands**, in an environment that requires
  them, such as `quote`, is reported as the error `flm.quote.bare-content`. The
  error is reported once for each run of such content between two quotation
  sections. The content is written as usual, at its place in the quotation.
- **A section command that is not written directly in the body of the
  quotation** is reported as the error `flm.quote.nested-section`. A section
  command must be written directly in the body of the environment, as in
  `\begin{quote}\text{…}\attributed{…}\end{quote}`. The command expands to the
  content of its argument.
- **An `\indent` after other content of its line** is reported as the error
  `flm.quote.indent-mid-line`, and is left out. The `\indent` commands of a line
  must come before all other content of the line.

## Annotations

*Annotations* are the marks that a reviewer adds to a document, such as a
highlighted passage or a remark written into the text. Each reviewer, called an
*annotator*, writes annotations with a command of their own. The program
configures the annotators, each with the name of its command and optional
initials
([`AnnotationsConfig`](crate::stdlib::features::annotations::AnnotationsConfig)).
The [`annotations`](crate::stdlib::features::annotations) feature then provides
one command for each annotator. By default, no annotator is configured, and the
feature provides no command.

With the `flm` program, the annotators can be configured in the front matter of
the document. For instance, the following front matter configures an annotator
whose command is `\phf` and whose initials are `PhF`:

```text
---
flm:
  features:
    annotations:
      annotators:
        phf: {initials: PhF}
---
```

The examples of this section use this annotator. The command of an annotator
writes two kinds of annotations:

| written | annotation |
|---|---|
| `\phf{a passage}` | a *highlight*: the passage is marked, and remains part of the text |
| `\phf a passage\endphf` | a highlight, ended by `\end` followed by the name of the command |
| `\phf[a remark]` | a *reviewer's comment*: a remark that is not part of the text |

```text
The result \phf{holds in every case}, as shown in
\phf[cite the lemma here] the appendix.
```

The text backend prints:

```text
The result [PhF] holds in every case, as shown in [PhF: cite the lemma here] the
appendix.
```

### Writing an annotation

You choose the form of an annotation with what you write after the command.
Write `{` for a highlight, `[` for a reviewer's comment, or the passage itself
for a highlight that ends at `\endphf`. You can write spaces and comments
between the command and the `{` or the `[`. The command takes one argument only.
A highlight and a reviewer's comment are two annotations, and you write each of
them with its own command, as in `\phf{holds}\phf[cite the lemma]`.

The form `\phf … \endphf` needs no braces, which is convenient for a long
passage. The `\endphf` must be written in the same group or environment as the
`\phf`: an `\endphf` inside a group or an environment that the passage opens
does not end the passage.

The content of an annotation is inline content or paragraphs. An annotation is
[block-transparent](#macros): a blank line in an annotation is a paragraph break
of the text around it, and the annotation continues in the next paragraph. For
instance, the text backend prints the source

```text
Some text \phf[A comment.

With multiple paragraphs.] More text
```

as

```text
Some text [PhF: A comment.

With multiple paragraphs.] More text
```

In the same way, a list in an annotation is a block of the text around it, and
remains part of the annotation. The initials of the annotator are written once,
at the start of the annotation.

The command of an annotator is defined in text mode only. Inside a formula,
write it in the argument of a text command, such as `\text{…}`.

### A copy without annotations

The program that renders the document can leave out all annotations, to produce
a clean copy
([`AnnotationsRenderOptions::hidden`](crate::stdlib::features::annotations::AnnotationsRenderOptions::hidden)).
With the `flm` program, give the option `-O annotations.hidden=true`. A
highlight then expands to its passage alone, and a reviewer's comment expands to
nothing. If a reviewer's comment contains a paragraph break, the paragraph break
remains in the clean copy: the text before the comment and the text after it
remain two paragraphs.

### Errors in annotations

A `\phf … \endphf` passage without its `\endphf` is reported as the error
`flm.annotations.unterminated`. The `\endphf` must be written before the end of
the group or environment that contains the `\phf`, and before the end of the
document. The passage is highlighted up to this end.

## Graphics

The command `\includegraphics[options]{path}` inserts an *image*, that is, a
picture stored in an image file, into the document. The path refers to the
image file, as in `figures/plot.png`, or is an address, as in
`https://example.org/a.svg`. The optional argument contains the options of the
image: its alternative text and its size. The
[`graphics`](crate::stdlib::features::graphics) feature provides the command.

```text
\begin{figure}
  \includegraphics[alt=A plot of the data, width=5cm]{figures/plot.png}
\end{figure}
```

The text backend prints the alternative text of the image, or its path if the
image has no alternative text:

```text
[image: A plot of the data]
```

The library itself does not read image files. The program that renders the
document can provide services that find an image file, determine its size and
convert it into another format (see the
[`graphics`](crate::stdlib::features::graphics) feature). Without these
services, each output refers to the image by its path as written. The `flm`
program provides these services (see [images](crate::guide::command_line#images)
in the command-line guide).

### Where an image can be written

By default, `\includegraphics` can be written only in the body of a float, such
as a `figure` or a `table` (see [floats](#floats)). Anywhere else, it is an
unknown command. With the setting
[`global`](crate::stdlib::features::graphics::GraphicsConfig::global) of the
`graphics` feature, the command can be written wherever text can be written,
for instance in a sentence, in the title of a heading or in a list item. With
the `flm` program, write `-O graphics.global=true`.

An image that is written directly in the body of a float is a block, the
content of the float. Everywhere else, an image is inline content, like a word
of the text around it. For instance, `See \includegraphics{icon.png} here.` is
one sentence that contains an image. To set an image apart from the text, write
it in a `figure`. A `figure` without `\caption` and without `\label` shows the
image alone, without a number and without a caption.

### The options of an image

The options are key-value pairs separated by commas, as in
`alt=A plot, width=5cm`. A value that contains a comma is written in braces, as
in `alt={A plot, before and after}` (see [key-value
arguments](#key-value-arguments-and-comma-separated-arguments)). Three keys are
available:

| key | value |
|---|---|
| `alt` | the *alternative text*, a description of the image for a reader who cannot see it; plain text, without commands or mathematics |
| `width` | the width at which the image is shown, a length |
| `height` | the height at which the image is shown, a length |

A *length* is a decimal number followed directly by a unit, as in `5cm`,
`2.5in` or `144pt`. The units are `pt`, `mm`, `cm` and `in`. A length must be
greater than zero. The unit `pt` is a point of 1/72 inch, as in CSS and
PostScript. LaTeX calls this unit a big point and writes it `bp`; the `pt` of
LaTeX is 1/72.27 inch.

### The size of an image

The size at which an image is shown is determined from its options and from the
size of the image file:

- If both `width` and `height` are given, the image is shown at this size.
- If only one of them is given, the other dimension is computed from the size of
  the image file, so that the image keeps its proportions. The computed
  dimension has the unit of the given one. For instance, with `width=5cm`, an
  image file of 340pt by 170pt is shown 5cm wide and 2.5cm high. If the size of
  the image file is not known, only the given dimension is written to the
  output.
- If neither is given, the image is shown at the size of the image file.

The size of an image file is known only when the program provides a service
that determines it
([`GraphicsInspector`](crate::stdlib::features::graphics::GraphicsInspector)).
The size of an image that is given by an address, such as
`https://example.org/a.svg`, is never known. When the size of an image is known
neither from its options nor from its file, the warning
`flm.graphics.unknown-size` is reported, and the image is written without a
size.

The program can also set a *magnification* for each output
([`GraphicsRenderOptions::magnification`](crate::stdlib::features::graphics::GraphicsRenderOptions::magnification)):
one factor for raster images, such as PNG and JPEG files, and one factor for
vector images, such as SVG and PDF files. The size determined above is
multiplied by this factor, including a `width` or a `height` given in the
options. Both factors are 1 by default.

Each valid `width` and `height` option is reported as the warning
`flm.graphics.resized`. The reason is that an image file prepared at the size at
which it is shown, with a resolution suited to this size, looks better than an
image file that a web browser or LaTeX scales to this size.

### The path of an image

The characters `%`, `#`, `~` and `\` are ordinary characters in the path of an
image, as in `\includegraphics{figures/plot-50%.png}`. Braces in a path must be
balanced, and they are part of the path.

In the template of a [user definition](#author-definitions), a placeholder in
the path is replaced by the characters of the argument. For instance, consider a
user definition `\fig` with one argument and the template
`\includegraphics{figs/#1.png}`. The source `\fig{plot}` then inserts the image
`figs/plot.png`. The argument that is placed into the path must be plain text.

### Errors in graphics

FLM reports the following problems with images:

- **A mistake in the options** is reported as an error. The option is ignored,
  and the image is written as usual. The errors are:
  - `flm.key-vals.unknown-key` for a key other than `alt`, `width` and `height`,
    as [for any command](#key-value-arguments-and-comma-separated-arguments);
  - `flm.graphics.missing-value` for a key without `=` and a value;
  - `flm.graphics.alt-not-text` for an alternative text that contains a command
    or mathematics;
  - `flm.graphics.not-a-length` for a `width` or a `height` that is not a
    length;
  - `flm.graphics.relative-unit` for a `width` or a `height` in the unit `em`
    or `tab`, which has no fixed size;
  - `flm.graphics.not-positive` for a `width` or a `height` that is zero or
    negative.
- **An empty path** is reported as the error `flm.graphics.empty-path`, and
  `\includegraphics` expands to nothing.
- **A path that is not plain text**, which can only come from the argument of a
  user definition, is reported as the error
  `flm.graphics.path-not-characters`, and `\includegraphics` expands to nothing.

These problems, except an unknown key, are found when a backend writes the image
to its output. The [`check`](crate::stdlib::CHECK_WORKFLOW) workflow, which
`flm check` runs, writes no output, and therefore does not report them.
`flm check -p text` reports them (see [checking a
document](crate::guide::command_line#checking-a-document)).

## Floats

A *float* is a block that contains a figure, a table or similar content,
together with an optional caption, labels and a number. The
[`floats`](crate::stdlib::features::floats) feature provides the environments
for floats. The name comes from LaTeX, which can move a float away from the
place where it is written. The text and HTML outputs show a float where it is
written. The recomposed LaTeX writes a numbered float as a LaTeX float
environment, which LaTeX places.

```text
\begin{figure}
  \includegraphics{plot.png}
  \caption{A plot of the data, before and after.}
  \label{figure:plot}
\end{figure}

See \ref{figure:plot}.
```

The text backend prints:

```text
[image: plot.png]

Figure 1: A plot of the data, before and after.

See Fig. 1.
```

By default, the `flm` program numbers figures and tables with roman numerals
and writes `Fig. I` and `Tab. I` (see [the program's
defaults](crate::guide::command_line#the-programs-defaults)).

### Float types

Each *float type*, such as `figure`, is written as an environment of the same
name, which takes no argument. Two float types are available by default:

- A `figure` must contain exactly one image, written with `\includegraphics`
  (see [graphics](#graphics)).
- A `table` must contain exactly one [table of cells](#tables-of-cells) or
  exactly one image.

The body of a float contains its content and the commands `\caption`, `\label`
and `\nonumber`, which are described below. These commands, whitespace and
comments are not part of the content.

A float is a block (see [paragraphs](#paragraphs)). A float can be written
between paragraphs, in a list item, in a footnote or in the `\block{…}` section
of a quotation. A float that is written in the text of a paragraph ends the
paragraph, and the text after the float begins a new paragraph.

The program can declare other float types
([`FloatsConfig`](crate::stdlib::features::floats::FloatsConfig)), each with
the content that it accepts, its numbering policy (see below) and the words
written before its number. For instance, a program can declare a float type
`diagram` that accepts any content. With the `flm` program, float types are
declared in the front matter, as in
`flm: {features: {floats: {types: {diagram: {handlers: [any]}}}}}` (see the
[command-line
guide](crate::guide::command_line#configuration-files-and-document-front-matter)).

### Captions, labels and numbers

The following three commands can be written in the body of a float, and nowhere
else. They must be written directly in the body, and can be written in any
order:

- `\caption{…}` gives the *caption* of the float, which is inline content. A
  float has at most one caption.
- `\label{type:label}` gives a [label](#labels-and-references) to the float. The
  label type, the part before the colon, is by default the name of the float
  type, as in `\label{figure:plot}` or `\label{table:sizes}`.
- `\nonumber` specifies that the float is not numbered.

Each float type has a *numbering policy*, the rule by which the floats of the
type are numbered or not:

- *Numbered when labeled*: a float is numbered when it has a `\label` and no
  `\nonumber`. This is the default policy, and the policy of `figure` and
  `table`.
- *Numbered*: every float is numbered, unless it has a `\nonumber`, as a
  displayed equation is.
- *Unnumbered*: no float of the type is numbered.

By default, the floats of one float type are numbered in one sequence through
the document: `Figure 1`, `Figure 2`, and so on. Tables are numbered in a
sequence of their own: `Table 1`, `Table 2`, and so on. With the numbering
options of a document, the floats can be numbered within sections, as in
`Figure 2.1` (see [the numbering options of a
document](crate::guide::numbering#the-numbering-options-of-a-document)).

Under its content, a float shows a line with its number and its caption. This
line is `Figure 1: ` followed by the caption for a numbered float with a
caption, `Figure 1` for a numbered float without a caption, and the caption
alone for an unnumbered float with a caption. A float with neither a number
nor a caption shows its content alone. The line always follows the content,
wherever the `\caption` is written in the body.

### References to floats

A reference to a numbered float expands to its number, preceded by the words of
the float type: `\ref{figure:plot}` expands to `Fig. 1`, and
`\ref[S]{figure:plot}` expands to `Figure 1` (see [the options of
`\ref`](#the-options-of-ref)). A reference to an unnumbered float expands to the
alternative text of its caption if the caption has one, and to the caption
otherwise.

The alternative text of a caption is given with the key `alt` in the optional
argument of `\caption`, as in
`\caption[alt=A plot]{A plot of the data, before and after.}`. The key `alt` is
the only key of this argument. Unlike in LaTeX, the optional argument of
`\caption` does not give a short caption.

The alternative text is shown only away from the caption. Therefore, it must be
[movable content](crate::guide::concepts_overview#movable-content), as the
alternative title of a heading must. It may contain formatting, references,
citations and mathematics without a number, as in
`\caption[alt={The map \(f\)}]{…}`. It must not contain footnotes, labels, or
numbered content such as an `equation`.

### Errors in floats

FLM reports the following problems with floats:

- **Content that the float type does not accept** is reported as the error
  `flm.floats.content-refused`. The message of the error contains a description
  of the content that the float type accepts. The content is written as if the
  float type accepted it.
- **A second `\caption`** is reported as the error
  `flm.floats.caption-repeated`, and is left out. The first `\caption` gives
  the caption of the float.
- **A `\caption`, `\label` or `\nonumber` that is not written directly in the
  body of the float** does not apply to the float, and is reported as the error
  `flm.lowering.field-not-read`.
- **A key other than `alt`** in the optional argument of `\caption` is reported
  as the error `flm.key-vals.unknown-key`, as [for any
  command](#key-value-arguments-and-comma-separated-arguments), and is ignored.
- **An `alt` without a value** is reported as the error
  `flm.floats.caption-missing-value`, and is ignored.
- **A footnote, a label or numbered content in the alternative text** of a
  caption is reported as the error `flm.movable.tied-to-place`, and is left as
  written.
- **A label whose type is not a label type of the float type** is reported as
  the error `flm.refs.label-type-not-accepted`, and does not label the float.
- **A `\nonumber` that has no effect** is reported as the note
  `flm.floats.nonumber-without-effect`. This is the case for a `\nonumber` in a
  float of an unnumbered type, in a float without a `\label` of a type that is
  numbered when labeled, and for a second `\nonumber` in the same float.
- **A reference to a float with neither a number nor a caption** is reported as
  the error `flm.refs.nothing-to-show`, and expands to the label as written.

Except for `flm.refs.label-type-not-accepted` and `flm.key-vals.unknown-key`, these
problems are found when a backend writes the float to its output. The
[`check`](crate::stdlib::CHECK_WORKFLOW) workflow, which `flm check` runs,
writes no output, and therefore does not report them. `flm check -p text`
reports them (see [checking a
document](crate::guide::command_line#checking-a-document)).

## Verbatim content

*Verbatim content* is text in which no character has a special meaning: a
backslash, a brace and a percent sign are ordinary characters, and the content
ends only at its end delimiter (see [verbatim
regions](crate::guide::concepts_overview#verbatim-regions)). The
[`verbatim`](crate::stdlib::features::verbatim) feature provides three macros
and two environments for verbatim content:

| written | verbatim kind | block role |
|---|---|---|
| `\verbtext+…+` | `text` | inline content |
| `\verbcode[lang]+…+` | `code` | inline content |
| `\verba[lang]+…+` | `a` | inline content |
| `\begin{verbatimtext}…\end{verbatimtext}` | `text` | inline content |
| `\begin{verbatimcode}[lang]…\end{verbatimcode}` | `code` | block |

The *verbatim kind* is the type of the content: text without formatting of its
own (`text`), computer code (`code`), or an identifier, such as a keyword or a
name (`a`). A backend can format each kind in its own way. For instance, the
recomposed LaTeX sets `\verbcode` in a typewriter font and `\verba` in italics.
The text backend prints all kinds in the same way.

```text
Inline \verbtext+a{b}\c+ text, the code \verbcode[python]+f(x) = 1+ and the
identifier \verba[rust]+struct+, then \begin{verbatimtext}raw {text}\end{verbatimtext}
in the same paragraph, and a code block:

\begin{verbatimcode}[python]
def f(x):
    return {x} + 1
\end{verbatimcode}
```

The text backend prints the content character by character, and keeps the line
breaks and the indentation of a block:

```text
Inline a{b}\c text, the code f(x) = 1 and the identifier struct, then raw {text}
in the same paragraph, and a code block:

def f(x):
    return {x} + 1
```

### Delimiters

The content of a macro begins after the first character that follows the
command and its optional argument `[lang]`. This character is the opening
delimiter:

- If the opening delimiter is `{`, `[`, `<` or `(`, the content ends at the
  matching `}`, `]`, `>` or `)`. Nested pairs of these characters are counted,
  so that the content may contain balanced pairs, as in `\verbcode{a{b}c}`.
- With any other opening delimiter, the content ends at the next occurrence of
  the same character, as in `\verbcode+a{b+`. The content may then contain
  unbalanced braces.

The content of an environment is its body, up to `\end{verbatimtext}` or
`\end{verbatimcode}`. A line break at the start of the body is not part of the
content.

The optional argument `[lang]` contains the name of the programming language in
which the content is written, as in `\verbcode[python]+f(x)+`. No standard
feature interprets the language. A backend that highlights syntax can use it,
and the HTML backend writes it as an attribute. The text backend does not print
it.

In the template of a [user definition](#author-definitions), a placeholder in
verbatim content is replaced by the characters of the argument, and `##` writes
a literal `#` (see [the template language](#the-template-language)).

### Errors in verbatim content

FLM reports the following problems with verbatim content:

- **A macro whose content has no closing delimiter** is reported as the error
  `core.verbatim.unterminated-verbatim`. The content extends to the end of the
  input.
- **A verbatim environment without its `\end{…}`** is reported as the error
  `core.environments.missing-terminator`. The content extends to the end of the
  input.
- **An argument of a user definition that is not plain text**, placed into
  verbatim content by the template, is reported as the error
  `flm.verbatim.content-not-characters`. The verbatim content is then written
  as the source of the argument.

## The document's title, authors and date

The title, the authors, the date and the abstract of a document form its
*metadata*, together with any other key that the author writes about the
document. They are not written in the body of the document. The program that
processes the document sets them
([`DocMeta`](crate::stdlib::features::metadata::DocMeta)), and the
[`metadata`](crate::stdlib::features::metadata) feature writes them before the
content of the document. The `flm` program reads them from the keys `title`,
`author`, `date` and `abstract` at the top level of the document's front matter
(see the [command-line
guide](crate::guide::command_line#configuration-files-and-document-front-matter)):

```text
---
title: The \emph{Art} of Parsing
author:
  - name: Ada Lovelace
    affiliation: Analytical Society
    email: ada@example.org
    note: Corresponding author
  - Charles Babbage
date: 1843
abstract: |
  A parser reads a text and returns its structure.
---
The content.
```

The text backend prints:

```text
==================
The Art of Parsing
==================

Ada Lovelace
  Analytical Society
  ada@example.org
  Corresponding author

Charles Babbage

1843

A parser reads a text and returns its structure.

The content.
```

The keys have the following values:

- `title` and `date` are one text each.
- `author` is one author or a list of authors. An author is either a text, the
  name of the author, or a map with the key `name` and the optional keys
  `affiliation`, `email` and `note`. The values of `affiliation` and `note` are
  one text or a list of texts. The value of `email` is an email address.
- `abstract` is one text, which can contain several paragraphs and blocks.

Each text is FLM text. For instance, a title can contain formatting and
mathematics, as in `The \emph{Art} of \(x^2\)`. The abstract is read as blocks,
and every other text as inline content: a paragraph break or a block, such as a
list, at the top level of such a text is an error. An email address is plain
text. A problem in a text is reported at its place in the front matter. A
document without metadata has nothing printed before its content.

The metadata may hold other keys. A key declared in the settings as a *field*
has a declared form, which the program checks, and its texts may be FLM text.
Pieces that show values of the metadata before or after the content are declared
in the settings too. The four keys above and the pieces that show them are the
default ones, and the settings can change or remove each of them (see [the
metadata](crate::guide::command_line#the-metadata) in the command-line guide).
Any other key is kept as written, and nothing is printed for it.

### Showing a value of the metadata: `\metadata`

The command `\metadata{path}` shows a value of the metadata at the place of the
command. The argument is the path of the value: a key, followed by the steps
below it, joined by `.`. A step is the key of a map, or the position of an item
of a list, counted from 0. For the front matter above,
`\metadata{author.0.affiliation}` shows `Analytical Society`:

```text
This paper was written at \metadata{author.0.affiliation}.
```

The command shows the value as follows:

- A text that is FLM text, such as the title, is shown as FLM content, with its
  formatting and its mathematics.
- Any other text, a number and a truth value are shown as their characters.
  For instance, `\metadata{author.0.email}` above shows `ada@example.org`.

The command is inline content, except where its path leads to a text that a
field declares as blocks, such as the abstract. There, the
command is a block: it stands between paragraphs and shows the paragraphs of
the text. Where such a command stands in a place that takes inline content only,
such as the argument of `\emph`, it is reported as any block written there.

The value is shown as content generated during processing, not as content of the
document. A label, a footnote or a numbered construct (such as a numbered
equation) in the value is an error, and a work that the value cites must also be
cited in the document's content. The command can also be written in a text of the
metadata, to show another value there.

The command reports the following errors at the command, and then shows
nothing:

- **A path at which the metadata holds no value**, or the value `null`, is
  reported as the error `flm.metadata.missing-value`.
- **A path that leads to a list or a map** is reported as the error
  `flm.metadata.unsupported-value`. Write the path of one of its items, such as
  `author.0.name`.
- **A text of the metadata that shows itself**, through its own `\metadata`
  command or through other texts, is reported as the error
  `flm.metadata.cyclic-text`. The texts of the cycle are not shown.

## Including files

The command `\input{file}` includes the content of another file at the place of
the command. The [`input`](crate::stdlib::features::input) feature provides the
command. The argument is the name of the file, as in `\input{parts/intro.flm}`.

The library itself does not read files. The program that processes the document
finds and reads the included file (see [`lang::input`](crate::lang::input)). The
`flm` program reads the file name relative to the folder of the file that
contains the command, and uses `/` between the names of folders on every system
(see [paths](crate::guide::command_line#paths) in the command-line guide). For
instance, `\input{parts/intro.flm}` in the file `docs/paper.flm` includes the
file `docs/parts/intro.flm`. If this file contains `\input{method.flm}`, this
command includes the file `docs/parts/method.flm`.

An included file is a *content input*, unless the author declares it a [heading
input](#a-file-that-opens-with-a-heading) in the front matter of the file. The
content of a content input continues the text around the command, as if it were
written in place of the command. For instance, if the file `summary.flm`
contains
`in short, positive,`, the source

```text
The results, \input{summary.flm} are shown below.
```

is one paragraph, which the text backend prints as:

```text
The results, in short, positive, are shown below.
```

In the same way, a list in an included file is nested in the list around the
command, and a label in one file can be referred to from the other files of the
document. Footnotes, equations and headings are numbered in reading order
through all the files of the document. The command `\input` can be written in a
paragraph, in a list item or in the body of an environment.

### The front matter of an included file

An included file can begin with a front matter of its own. With the `flm`
program, the front matter of an included file can contain two keys under
`flm`:

- `parsing` contains the [parsing settings](#how-the-source-is-read) for the
  content of the file, as in `flm: {parsing: {dollar_math: true}}`. These
  settings apply only to the content of the file. A parsing setting that the
  author does not write there has the value that applies at the `\input`
  command.
- With `input_as`, the author declares the file a heading input (see [a file
  that opens with a heading](#a-file-that-opens-with-a-heading)).

The other settings under `flm`, such as the packages and the features that the
document uses, apply to the whole document. They are written in the front
matter of the primary file, which is the file that the program is asked to
process. Such a setting in an included file is reported as the error
`flm.input.front-matter`, and the file is still included.

### A file that opens with a heading

A *heading input* is an included file that forms a part of the document with a
heading of its own, such as a chapter. With the `flm` program, the author
declares the heading with the key `flm.input_as` in the front matter of the
file, and writes the title of the heading under the key `title`:

```text
---
title: The \emph{Art} of Parsing
flm:
  input_as:
    heading: section
    label: sec:art
---
The section's text.
```

If this file is `art.flm`, the command `\input{art.flm}` includes it as the
heading `\section{The \emph{Art} of Parsing}` with the label `sec:art`, followed
by the content of the file. The keys of `input_as` are:

- `heading`: the name of a heading command without its backslash, as in
  `section`. The heading is written with this command, and is numbered and
  referred to like any other heading written with it.
- `label` (optional): the label of the heading. The label must not contain a
  brace.
- `numbered` (optional): with `numbered: false`, the heading is written with the
  starred form of the command, as `\section*`, and is not numbered. The default
  is `true`.

The title is FLM text. A problem in the title is reported at its place in the
front matter.

The command `\input` of a heading input is a block (see
[paragraphs](#paragraphs)). If it is written in the text of a paragraph, it ends
the paragraph, and the text after it begins a new paragraph. The content of a
heading input is a separate text: a paragraph does not continue into it or out
of it. As for a content input, footnotes, equations and headings are numbered in
reading order through the files.

A heading input can include other files, both content inputs and heading
inputs. A heading input can be included at one place of a document only. Only a
program that assembles a whole document from its files can include a heading
input ([`model::assemble`](crate::model::assemble)). The `flm` program does.

A heading input included in an xnote of a listed kind, such as a footnote, is
written in the xnote's entry, in the list of the xnote's kind (see
[xnotes](#xnotes)). Where the list that holds the xnote is not written, the
heading input is not written either; its heading keeps its number and its line
in the table of contents.

### Errors in included files

FLM reports the following problems at the `\input` command. In each case, the
command includes nothing, and expands to a *dropped mark* that contains the
command. The text backend prints this mark as `[dropped: \input{…}]`, with the
argument of the command.

- **An argument that is not plain text** is reported as the error
  `flm.input.reference-not-plain`.
- **A file that cannot be read**, for instance because it does not exist, is
  reported as the error `flm.input.unreadable`.
- **An `\input` in a program that provides no way to read included files** is
  reported as the error `flm.input.unavailable`.
- **A file that includes itself**, directly or through other files, is
  reported as the error `flm.input.includes-itself`.
- **A chain of more than [`DEPTH_LIMIT`](crate::lang::input::DEPTH_LIMIT) (32)
  nested inclusions** is reported as the error `flm.input.too-deep`.
- **An `\input` in the template of a [user definition](#author-definitions)**,
  or in the default value of one of its arguments, is reported as the error
  `flm.input.in-definition`.
- **A heading input that is included a second time** is reported as the error
  `flm.input.placed-twice`, at the second `\input`.
- **A heading input in a program that does not assemble a whole document** is
  reported as the error `flm.input.heading-outside-document`.
- **A value of `input_as.heading` that is not a command name** is reported as
  the error `flm.input.heading-command`.

The following problems do not prevent the inclusion:

- **A problem in the front matter of an included file** is reported as the
  error `flm.input.front-matter`, at its place in the file.
- **A label of a heading input that contains a brace** is reported as the error
  `flm.input.heading-label`. The file is included, and its heading has no
  label.

A problem in the content of an included file is reported at its place in this
file, together with the chain of `\input` commands that led to it.

## Author definitions

A **user definition** is a macro, an environment or a special character sequence
that a document's author or the program defines by *substitution*: a name, an
argument syntax, a **template** and the parsing modes it is defined for
([`Definition`](crate::lang::rewrites::userdefs::Definition)). The template is FLM
text with placeholders that stand for the arguments. Every use of the name is
replaced by its template, filled in with what the use site wrote, before the
document is rendered, on every output except the recomposed LaTeX, which can
keep a use site as a call of the definition (see [when a definition is
expanded](#when-a-definition-is-expanded)).

User definitions are declared in the settings of the
[`userdefs`](crate::stdlib::features::userdefs) feature, never in the document's
body, so a document cannot define a command inside itself: FLM has no
`\newcommand`. The `flm` program reads them from its own settings, from a data
package the document uses, or from the document's front matter (see the
[command-line
guide](crate::guide::command_line#configuration-files-and-document-front-matter)).
A program built on the library gives them as a
[`UserdefsConfig`](crate::stdlib::features::userdefs::UserdefsConfig), which the
standard features take through
[`StdlibConfig::userdefs`](crate::stdlib::StdlibConfig::userdefs). User
definitions are fixed when the registry is built, before the document's body is
read, and the body can neither add to them nor switch them off.

FLM keeps an unknown command inside mathematics as written (see
[mathematics](#mathematics)). A `\newcommand` written inside a formula is
therefore kept as part of the formula, and it is not an FLM definition. A user
definition that applies in mathematics mode, as it does by default (see [the
parsing modes a definition applies
in](#the-parsing-modes-a-definition-applies-in)), is expanded inside a formula as
it is elsewhere.

Three callable kinds can be defined; they differ only in how a use site is
written:

| declared with | written in the document |
|---|---|
| [`Definition::macro_`](crate::lang::rewrites::userdefs::Definition::macro_) | `\name`, with its arguments after it |
| [`Definition::environment`](crate::lang::rewrites::userdefs::Definition::environment) | `\begin{name}` … `\end{name}` |
| [`Definition::specials`](crate::lang::rewrites::userdefs::Definition::specials) | the trigger characters, wherever they are written |

A macro and an environment may have the same name: they are two user
definitions.

Here are three user definitions and a document that uses them, rendered by the
text backend:

```rust
# use std::sync::Arc;
# use flm_core::core::assembly::make_doc;
# use flm_core::model::doc::{DocContent, FragmentLayout};
# use flm_core::core::plan::{Overrides, Plan};
# use flm_core::core::registry::{PackageEntry, RegistryBuilder, RegistryInputs};
# use flm_core::core::run::{Externals, Run, RunOptions};
# use flm_core::lang::{FlmOrigin, ParseOptions, parse_fragment};
# use flm_core::model::options::OptionValues;
# use flm_core::stdlib::backends::text::{self, TEXT_OUTPUT};
# use flm_core::techy::source::Source;
use flm_core::lang::mint::ArgDef;
use flm_core::stdlib::features::userdefs::{Definition, ExpandPolicy, UserdefsConfig};
use flm_core::stdlib::{self, StdlibConfig};

let userdefs = UserdefsConfig::new()
    // `\hello{name}` — one mandatory argument, referred to by its name.
    .definition(
        Definition::macro_("hello", vec![ArgDef::mandatory("name")])
            .content("Hello, #{name}!"),
    )
    // `\begin{note}…\end{note}` — the body is `#{body}`.
    .definition(Definition::environment("note", Vec::new()).content("[Note: #{body}]"))
    // `\version` — no argument, and expanded in every plan.
    .definition(
        Definition::macro_("version", Vec::new()).content("1.0").expand(ExpandPolicy::Always),
    );

let mut builder = RegistryBuilder::new();
builder.use_package(stdlib::add_features(PackageEntry::new("std"), StdlibConfig::new().userdefs(userdefs)));
builder.use_package(flm_core::math_passthrough::package());
let registry = builder.build(&RegistryInputs::new())?;

let markup = "\\hello{World}, \\begin{note}a note\\end{note}, version \\version.\n";

# let source = Arc::new(Source::new(markup).with_origin(FlmOrigin::none()));
# let fragment = parse_fragment(
#     registry.lang(),
#     source,
#     FragmentLayout::default(),
#     &ParseOptions::default(),
# )?;
# let mut content = DocContent::new();
# content.place(Arc::new(fragment));
# let doc = Arc::new(make_doc(content, OptionValues::new(), &registry));
# let plan = Arc::new(Plan::for_workflow(&registry, text::WORKFLOW, &Overrides::none())?);
# let mut run = Run::new(doc, plan, Externals::none())?;
# run.execute(&RunOptions::new())?;
# let output = run.table(TEXT_OUTPUT)?.expect("the `text` workflow writes it");
assert_eq!(output.text, "Hello, World!, [Note: a note], version 1.0.\n");
# Ok::<(), Box<dyn std::error::Error>>(())
```

A user definition declares its arguments with the same argument kinds as any
other element ([`ArgStdKind`](crate::lang::mint::ArgStdKind); see the table under
[macros](#macros)), so it can take an optional argument, a star, a key-value
argument or a verbatim argument exactly as a built-in command does. The
arguments a use site writes are *already parsed* when they are copied into the
template; a user definition cannot change how its own arguments were read. A
placeholder is replaced by the argument's *content*, what the use site wrote
between the argument's delimiters, and nothing else: the braces, the brackets or
the delimiters of a verbatim argument are the syntax of the call, not part of the
argument. So `\c{x%y}`, where `\c` declares one verbatim argument and has the
template `see #1`, gives the text `see x%y`. The two kinds of argument that hold
several entries are not content: a comma-separated argument is a list, and a
key-value argument is a map. A template reads each entry on its own (see
[arguments that are lists or maps](#arguments-that-are-lists-or-maps)), or gives
all of them to a command (see [lists given to a command](#lists-given-to-a-command)).

### The template language

A template is ordinary FLM text with one additional character, `#`
([`PLACEHOLDER_ESCAPE`](crate::lang::rewrites::userdefs::template::PLACEHOLDER_ESCAPE)),
which introduces a *placeholder*: a reference to an argument, to the body, or to
a name whose value the program computes
([`template`](crate::lang::rewrites::userdefs::template)).

| written in a template | stands for |
|---|---|
| `#1` … `#9` | the argument at that position, counted from one |
| `#{name}` | the argument declared under that name |
| `#{12}` | the twelfth argument: the braced form reaches beyond the ninth |
| `#{body}` | an environment's body ([`BODY_REFERENCE`](crate::lang::rewrites::userdefs::template::BODY_REFERENCE)) |
| `#{author.0.name}`, `#{options.unit}` | a value below the value of a name, reached through a path (see [references and values](#references-and-values)) |
| `#[f]{a, b}` | what the function `f` returns for the values of `a` and `b` (see [placeholder functions](#placeholder-functions)) |
| `##` | a literal `#` |

The library uses the same language where it needs a template itself: a counter
style's number template writes `#{arabic}`, a counter's within template
writes `#{flm.headings.section}`, and a piece of the metadata writes `#{title}`
(see [the numbering guide](crate::guide::numbering), [the
metadata](crate::guide::command_line#the-metadata) and [the template language
shared by
features](crate::guide::concepts_overview#the-template-language-shared-by-features)).
There a name stands for a number or for a value of the front matter rather than
for an argument, and the mechanism is
this one: the same spelling, the whole template parsed at once, and content
substituted at each use.

Only one digit follows a bare `#`, as in TeX: in a template of a macro with one
argument, `#12` is the argument followed by the character `2`. The whitespace
after a placeholder is kept (`#1 and` keeps the space), unlike the whitespace
after a macro name.

The numbering can be shifted. A user definition may declare an **argument number
offset**
([`Definition::argument_number_offset`](crate::lang::rewrites::userdefs::Definition::argument_number_offset)),
one value for the whole definition, which makes `#1` refer to the argument at
that index: with an offset of one, `#1` is the *second* declared argument, and
the first one can be reached only by its name. Placeholders written with a name
are never shifted, and a default value keyed by a number follows the same
numbering as the template.

Everything else in a template is read in the registry's own language, so a
template may use any command the registry declares, other user definitions
included. A template is read once, when the registry is built, in the parsing
state that applies at the top level of a document: a template means the same
wherever it is used, and it cannot use a command that is available only where
the definition is used.

A command that is available only inside one environment, such as `\cell` inside
a table of cells, `\item` inside a list or `\\` inside a quotation's lines, is
therefore not available on its own in a template: a user definition whose
template is `\cell<#1>[#2]{#3}` is reported when the registry is built
([`BadDefinition`](crate::lang::rewrites::userdefs::BadDefinition)), regardless
of where it would be used; the registry is still built, and each use site of the
definition is reported (see [errors in author
definitions](#errors-in-author-definitions)). A template that writes the whole
environment may use such commands, since the environment makes them available
inside itself: `\begin{cells}\cell<#1>[#2]{#3}\end{cells}` is accepted where the
registry makes `cells` available at the top level of a document, and
`\begin{itemize}\item #1\end{itemize}` always is.

Two kinds of argument are not read as FLM content: the characters of a label or
of a reference target (`\label{…}`, `\ref{…}`), and verbatim content
(`\verbcode{…}`). Inside both, in a template, `#` still introduces a placeholder
and `##` still writes a literal `#`, so a user definition can pass its argument
into a label, a reference target or raw text. The template
`\section{#{title}}\label{sec:#{key}}` gives each heading it writes a label made
from its `key` argument, and `(see \ref{#1})` refers to the label the use site
writes. In a document, `#` is an ordinary character in both. A template that
declares a label must have the expansion policy `Always` (see [when a definition
is expanded](#when-a-definition-is-expanded)) for a document rendered to the
recomposed LaTeX: there a per-plan definition is written once, as a LaTeX
definition, and a label, a fact about the document, cannot be stated once for
every use; each use site is then the Error
`flm.userdefs.kept-template-declares-point`.

The same mechanism lets a user definition put its argument into code:

```text
\py{f(x)}
```

with the template `\verbcode[python]+#{code}+` prints

```text
f(x)
```

Nothing else of the markup language is recognized inside a template's verbatim
content (a special character sequence written there stays plain text), and in
the braced placeholder form `#{name}`, the name is read as plain characters, as
the example above shows.

What a placeholder puts inside verbatim content is read as characters: text as it
is, and a brace group of an ordinary argument as its characters without the
braces (`abc` for `a{b}c`). A command, a special character sequence or a formula
has no characters to give: the verbatim command or environment reports it as an
error (`flm.verbatim.content-not-characters`) and shows the content written as its source instead, so `\code{\emph{x}}`,
for a template `\verbcode{#1}` over an ordinary argument, shows `\emph{x}` as
code.

### References and values

What stands between the braces of a placeholder is a *reference*: a name, then a
*path* of zero or more steps, joined by `.`. In `#{author.0.name}`, the name is
`author`, and the steps are `0` and `name`. A step below a list is the position
of an item, counted from 0, and a step below a map is a key. A name may contain
dots itself, as `flm.headings.section` does. A reference that is a name as a
whole is this name. Otherwise, its name is the longest name available to the
template that the reference begins with, up to a dot, and the rest is the path.

A name stands for a *value*
([`TemplateValue`](crate::lang::rewrites::userdefs::TemplateValue)). In a user
definition, the value of an argument is a list for a comma-separated argument, a
map for a key-value argument, and content for an argument of any other kind and
for the body. There is no path below content. The fields of the
[metadata](crate::guide::command_line#the-metadata) and the results of
[placeholder functions](#placeholder-functions) have values of every type.
What a placeholder writes depends on the type:

| the value | what the placeholder writes |
|---|---|
| absent: an argument left out that has no default value, `null`, or a step that leads to nothing | nothing |
| content: an argument that is not a list or a map, the body, a default value of such an argument, or a text of the metadata that is written in FLM markup | its nodes |
| a text | its characters, which are never read as markup |
| a truth value or a number | its characters: `true`, `2026`, `6.5` |
| a list or a map | its entries, where the placeholder stands alone as an entry of an argument that is a list (see [lists given to a command](#lists-given-to-a-command)); elsewhere nothing, and the error `flm.userdefs.unwritable-value` is reported |

- **A missing step gives the absent value.** With two authors,
  `#{author.9.name}` writes nothing. A step that no value of the name can have is
  an error in the template, reported as a reference to an unknown name is (see
  [errors in author definitions](#errors-in-author-definitions)). An example is
  `#{1.name}` in the template of a user definition whose first argument is a
  mandatory argument, because this argument is content.
- **A list or a map is not written directly.** A [loop](#loops) writes the items
  of a list, and a path leads to one value of a map. A command that reads a list
  can [take its entries](#lists-given-to-a-command). In a piece of the metadata,
  a placeholder can also stand for a list or a map as a whole, which a command
  such as `\authorbylines` reads. The error has the identifier
  `flm.metadata.unsupported-value` there (see [the
  metadata](crate::guide::command_line#the-metadata)).
- **An empty text writes nothing.** An argument that receives nothing but an
  empty text is therefore blank: in `\note{#{remark}}`, where `remark` is an
  empty text, `\note` receives an empty argument.
- **Inside a formula**, a number stands as its characters: if the value of `n`
  is the number 3, the template `x_{#{n}}` gives `\(x_{3}\)`. A text and a truth
  value are shown literally, as the argument of the command `\text` is (see
  [text inside mathematics](#text-inside-mathematics)): if the value of `kind`
  is the text `a_b & c`, the template `x_{#{kind}}` gives a subscript that shows
  these seven characters, and the formula reads none of them as LaTeX. In the
  argument of a text command of the formula, as in `\text{#{kind}}`, the
  characters are written as in any other text. In an argument that is data and
  not part of the formula, such as the label of `\label`, they are written as
  they are. In a registry without the feature `math`, which declares `\text`, a
  text or a truth value inside a formula is the error
  `flm.userdefs.text-in-formula`, and nothing is written for it.
- **In the argument of a text command**, content that a placeholder places there,
  such as an argument or a default value, is content of that text. It is not read
  again. Take a definition with the template `\text{#1 is \emph{large}}`, used
  inside a formula with the argument `y_1`. The formula shows the text
  "y_1 is *large*": the underscore is a character of the text and begins no
  subscript.

### Arguments that are lists or maps

A user definition can declare a [key-value argument or a comma-separated
argument](#key-value-arguments-and-comma-separated-arguments). Its template reads
the entries of such an argument one by one:

```yaml
flm:
  features:
    userdefs:
      macros:
        plot:
          args: [{syntax: key-vals, name: options, keys: [{name: unit}, {name: log}]}, {syntax: comma-list, name: axes}]
          content: '\Foreach{x}{#{axes}}[join={, }]{\emph{#{x}}}\IfValueT{#{options.unit}}{ in #{options.unit}}\IfBooleanT{#{options.log}}{ (logarithmic)}'
```

With this front matter, `\plot[unit=km, log]{distance, height}` reads "distance,
height in km (logarithmic)", and `\plot{time}` reads "time". The names of the axes
are emphasized. The key `log` switches the last part on. It can also be written
`log=true`, and with `log=false` the part is left out ([conditionals](#conditionals)).

- **A comma-separated argument is a list.** Each item is content. A
  [loop](#loops) reads the items, and `#{axes.0}` is the first item. An empty item
  is left out, so the list of `{}` has no item.
- **A key-value argument is a map.** `#{options.unit}` is the value of the key
  `unit`. By default, the value is content, also where it looks like a number, and
  it is empty content where the use site writes `unit=`. A key
  written without a value, such as `log`, is `true`. A key that the use site does
  not write has the absent value. Where the use site writes a key twice, the last
  one counts.
- **The definition states which keys the argument accepts.** `keys` lists them, each
  with its `name`: the argument `options` above accepts the keys `unit` and `log`.
  With `additional_keys: true`, the argument also accepts every key that `keys` does
  not list. By default, `additional_keys` is `false` and `keys` lists no key, so an
  argument declared as `{syntax: key-vals, name: options}` accepts no key. A use
  site that writes another key is reported with the error
  `flm.key-vals.unknown-key`: with `\plot[scale=2]{time}`, the key `scale` of
  `\plot` ([key-value
  arguments](#key-value-arguments-and-comma-separated-arguments)). Use
  `additional_keys: true` where the template [gives the whole map to a
  command](#lists-given-to-a-command), which has keys of its own.
- **A template reads only the keys that the argument accepts.** A definition whose
  template contains `#{options.scale}` is refused when the registry is built, with the
  error `flm.userdefs.bad-placeholder`, unless `options` lists the key `scale` or
  accepts additional keys.
- **The value of a key can itself be a list or a map.** For this, the declaration of
  the argument gives the key a value with the syntax `comma-list` or `key-vals`. For
  instance, with the argument
  `{syntax: key-vals, name: options, keys: [{name: styles, value: {syntax: comma-list}}]}`,
  a use site writes `[styles={dashed, thick}]`, and the template writes the styles with
  the loop `\Foreach{s}{#{options.styles}}[join={, }]{\emph{#{s}}}`. If a key `size`
  is declared as `{name: size, value: {syntax: key-vals, keys: [{name: width}]}}`, a use
  site writes `[size=[width=3]]`, and `#{options.size.width}` is content.
- **The plain form is content.** A key-value argument declared with
  `plain_form: true` can also be written as one text without keys, as in
  `\item[My tag]`. It is then content, as an optional argument is.

### Lists given to a command

Some commands read a list themselves: `\ref` and `\cite` take several labels or
keys, and `\section` takes options (see [key-value arguments and comma-separated
arguments](#key-value-arguments-and-comma-separated-arguments)). A template can
give such a command a whole list or map with one placeholder. A user definition
can thus pass on all the labels or all the options that its use site writes,
without naming each of them:

```yaml
flm:
  features:
    headings: {numbering: {up-to-depth: 1}}
    userdefs:
      macros:
        seealso:
          args: [{syntax: comma-list, name: labels}]
          content: '(see also \ref{#{labels}})'
        topic:
          args: [{syntax: key-vals, name: options, additional_keys: true}, {syntax: mandatory, name: title}]
          content: '\section[numbered=false, #{options}]{#{title}}'
```

With this front matter, `\seealso{sec:a, sec:b}` writes
`(see also \ref{sec:a, sec:b})`, which refers to both sections. `\topic{Notes}`
writes a heading without a number, and `\topic[numbered, toc=false]{Notes}` one
that has a number and is not listed in the table of contents. The argument `options`
is declared with `additional_keys: true`, because the keys that it takes are those of
`\section`, which `\topic` does not list ([arguments that are lists or
maps](#arguments-that-are-lists-or-maps)).

The value of an additional key is ordinary content. If the command reads the value of a
key as a list or a map, the definition that passes the keys on must therefore declare this
key too, with the same syntax:

```yaml
flm:
  features:
    userdefs:
      macros:
        curve:
          args: [{syntax: key-vals, name: options, keys: [{name: color}, {name: styles, value: {syntax: comma-list}}]}, {syntax: mandatory, name: title}]
          content: '#{title}:\Foreach{s}{#{options.styles}}{ (#{s})}'
        mycurve:
          args: [{syntax: key-vals, name: options, keys: [{name: styles, value: {syntax: comma-list}}], additional_keys: true}, {syntax: mandatory, name: title}]
          content: '\curve[color=red, #{options}]{#{title}}'
```

With this front matter, `\mycurve[styles={dashed, thick}]{Speed}` reads "Speed: (dashed)
(thick)", as with `\curve`. If `\mycurve` did not declare the key `styles`, `\curve` would
receive one style, and the result would be "Speed: (dashed, thick)", without a report. The
same holds for a key whose value has the syntax `key-vals`, such as `[size=[width=3]]`: if
the definition does not declare the key, the command receives a key `width=3` without a
value in the place of the key `width`. It reports this key with the error
`flm.key-vals.unknown-key`, unless the value of `size` accepts additional keys.

The rule: where an entry of the list consists of one placeholder, whitespace and
comments aside, the entries that the value of the placeholder gives take the place
of this entry.

- **A list gives one entry for each item.** The item is the whole entry, including
  its commas.
- **A map gives one entry for each key**: the key alone where its value is `true`,
  and `key={value}` otherwise. A key with the absent value gives no entry. The items
  of a comma-separated argument have no keys, so a map there is an error.
- **The value decides, wherever it comes from.** In a piece of the metadata,
  `\ref{#{keywords}}` refers to each label of the list `keywords`, and
  `\section[#[f]{options}]{…}` takes its options from the map that the
  [function](#placeholder-functions) `f` returns.
- **A value of any other type is one entry.** An ordinary argument that receives
  `a,b` is therefore one entry, as in any list. In a piece of the metadata,
  `\ref{#{related}}` refers to one label for `related: sec:a`, and to each label for
  a list.
- **Where there is nothing, there is no entry.** An absent value, and a text or
  content that is empty or holds only whitespace and comments, gives no entry.
  `\ref{sec:a, #{more}}` thus refers to `sec:a` alone at a use site that does not
  write the optional argument `more`.
- **Other entries can stand beside the placeholder**, as `numbered=false` above. The
  last entry of a key counts, so an entry before the placeholder is a default, which
  the use site can change: the template
  `\includegraphics[width=3cm, #{options}]{#{file}}` gives the image a width of 3 cm
  where the use site does not write the key `width`.
- **An entry has the meaning that the command gives it**, as if it were written in the
  template.
- **A wrong key is reported for the command that receives it.** `\topic` accepts every
  key, so `\topic[tco=false]{Notes}` is reported once, for the key `tco` of
  `\section`. A definition that lists its keys reports a wrong key itself.
- **The value of a key can itself be a list or a map** where the command declares such
  a value for the key. Elsewhere, such a value is the error
  `flm.userdefs.unwritable-value`.
- **An argument with a plain form** accepts such a placeholder too: in `\item[#{o}]`,
  the entries of the map `o` are the options of the item. If the value of `o` is
  content or a text, it is the tag. If there is no entry, the item is the same as
  `\item[]`: it has its usual number or symbol.

### What a template passes on

An argument that a template gives to a command stands between its delimiters:
`\textbf{#1}`, `\section[#{options}]{#{title}}`. A placeholder may not be the argument of a
command without braces. A definition with the template `\textbf#1` is refused when the
registry is built, with the error `flm.userdefs.bad-placeholder`. In LaTeX, the same
characters mean something else: `\textbf#1` gives `\textbf` only the first token of the
argument. The same rule holds for `##`. It does not concern a placeholder that follows a
command without being its argument, as in `\item #1`. The commands of a formula that FLM
leaves to LaTeX, such as `\frac`, read no argument in FLM, so `\(\frac#1#2\)` and
`\(x^#1\)` are accepted.

The arguments of the commands of a template are read when the template is read, before any
use site gives a value to a placeholder. A mark of the syntax, such as the star of
`\section*` or the `^` of an argument written `^{…}`, is therefore written in the template
itself. A placeholder cannot provide it: in `\section#1{#2}`, `#1` is read as the title of
the heading, and is reported because it has no braces.

Pass a switch on as a key instead. A star is a convenience for the person who types the
text, and a command that other definitions build on takes its switches as keys:
`\section*{…}` means the same as `\section[numbered=false]{…}`. The following definition
passes on all the keys that its use sites write, and has a star of its own:

```yaml
flm:
  features:
    headings: {numbering: {up-to-depth: 1}}
    userdefs:
      macros:
        topic:
          args: [{syntax: star, name: star}, {syntax: key-vals, name: options, additional_keys: true}, {syntax: mandatory, name: title}]
          content: '\section[numbered=\IfBooleanTF{#{star}}{false}{true}, #{options}]{#{title}}'
```

With this front matter, `\topic{Notes}` writes a numbered heading, and `\topic*{Notes}` and
`\topic[numbered=false]{Notes}` write one without a number.

### Default values

An argument that the use site did not write can be given a default value, itself
a template
([`Definition::default`](crate::lang::rewrites::userdefs::Definition::default),
keyed by the argument's name or by the number a template writes it as). Take a
macro `\unit[u]{n}`, with an optional unit and a mandatory number, whose
template is `#{n} #{u}` and whose argument `u` defaults to `m`. A document writes

```text
A length of \unit{3} and \unit[km]{3}.
```

and gets

```text
A length of 3 m and 3 km.
```

The default value of a [key-value or comma-separated
argument](#arguments-that-are-lists-or-maps) is the text between the delimiters of
the argument, and is read as the argument is: the default value `unit=m, log` of the
argument `options` stands for `[unit=m, log]`. As in a use site, a value that
contains a `]` must stand inside braces, and a key that the argument does not accept is
the error `flm.key-vals.unknown-key`: the definition is then refused when the registry
is built. The default value applies only where the
use site leaves out the whole argument. If the use site writes `[log]`, then `unit`
has the absent value.

### Conditionals

A template can ask four different questions about a value, each written as a
macro whose first argument is one placeholder. They are easy to confuse, so they
are listed here side by side
([`ConditionalTest`](crate::lang::rewrites::userdefs::template::ConditionalTest)):

| family | asks |
|---|---|
| `\IfProvidedT/F/TF` | did the use site *write* this argument? |
| `\IfValueT/F/TF`, and the negation `\IfNoValueT/F/TF` | is there a value? A default value is one |
| `\IfBooleanT/F/TF` | does the value hold, read as a truth value (`true` or `false`)? |
| `\ifblank`, and the negation `\notblank` | is there nothing in the value? |

The answers for each value:

| the value | `\IfProvidedTF` | `\IfValueTF` | `\IfBooleanTF` | `\ifblank` |
|---|---|---|---|---|
| an argument left out, without a default value | no | no | no | blank |
| an argument left out, with the default value `true` | no | yes | yes | not blank |
| a marker written, such as `*` | yes | yes | yes | not blank |
| an argument written, empty (`[]`, `{}`) | yes | yes | no | blank |
| an argument written, with the content `true` | yes | yes | yes | not blank |
| an argument written, with the content `false` | yes | yes | no | not blank |
| an argument written, with any other content | yes | yes | an error | not blank |
| `null`, or a missing key or position | an error | no | no | blank |
| the truth value `false`, or the number 0 | an error | yes | no | not blank |
| an empty text, an empty list or an empty map | an error | yes | no | blank |
| the truth value `true`, any other number, any other list or map | an error | yes | yes | not blank |
| the text `true` | an error | yes | yes | not blank |
| the text `false` | an error | yes | no | not blank |
| any other text | an error | yes | an error | not blank |

- **`\IfBooleanT/F/TF` reads the words `true` and `false`** in content and in a
  text. Whitespace and comments around the word are ignored. Any other content or
  text, such as `yes`, `0`, whitespace alone, a command or a formula, is the error
  `flm.userdefs.bad-truth-value` at the use site, and the test does not hold. A key
  of a key-value argument that switches something can thus be written `log`,
  `log=true` or `log=false`.
- **"Is there something in the value?"** is another question, which `\notblank`
  asks: `\notblank{#1}{Title: #1}{}` writes the title where the argument is
  written with content.
- **Content is blank when it is empty or holds only comments.** Whitespace counts
  as content, so `\m{ }` is not blank while `\m{}` is.
- **`\IfProvidedT/F/TF` asks about the use site**, so it accepts an argument or
  `#{body}` only. On any other placeholder, such as one key of an argument, a value
  of the metadata, a loop variable or a placeholder with a function, it is an error
  in the template.
- **The test argument of `\ifblank` and `\notblank`** may hold any content
  instead of one placeholder.
- **"The list has an item"** is written with `\IfBooleanT`:
  `\IfBooleanT{#{keywords}}{Keywords: …}`. In this guide, `keywords` is a field of
  the metadata that the document declares as a list of texts, with
  `keywords: {type: array, items: {type: string}}` in the setting `fields` of the
  feature `metadata` ([declaring a field](crate::guide::command_line#the-metadata)).

The suffix says which branches follow the test: `…T` takes one branch, used when
the test holds, `…F` one, used when it fails, and `…TF` two, the first for
success. `\ifblank{test}{blank}{full}` and `\notblank{test}{full}{blank}` always
take both. The fourteen conditionals are listed in
[`Conditional::ALL`](crate::lang::rewrites::userdefs::template::Conditional::ALL).

A conditional is evaluated where the document is expanded, so nothing of it
reaches a rendered page. The one output that keeps user definitions rather than
expanding them, the recomposed LaTeX, keeps the conditionals too: each becomes
the branch its result selects where that result cannot change from one use site
to the next, or a test of LaTeX's own over a value the call carries where it can.
The few definitions whose blank test LaTeX would answer differently are expanded
there. The [rendering guide](crate::guide::rendering#conditionals) shows what each
conditional becomes.

A template for `\greet[title]{name}` reading

```text
Hello, \IfValueT{#1}{#{title} }#{name}!
```

turns

```text
\greet{Ada} \greet[Dr]{Ada}
```

into

```text
Hello, Ada! Hello, Dr Ada!
```

Only the selected branch remains, and placeholders inside it are filled in like
any others.

### Loops

The macro `\Foreach` of the template language writes its last argument, the
*body*, once for each item of a list:

```text
\Foreach{variable}{list}[keys]{body}
```

For instance, this front matter declares a piece of the metadata that lists the
authors of the document in one sentence:

```yaml
author: [{name: Ada}, {name: Bob}, {name: Cy}]
flm:
  features:
    metadata:
      pieces:
        by:
          content: 'By \Foreach{a}{#{author}}[join={, }, join_last={, and }, join_pair={ and }]{#{a.name}}.'
```

The piece reads "By Ada, Bob, and Cy.". With two authors it reads "By Ada and
Bob.", and with one author "By Ada.".

**The loop variable** (`a`) is a name of letters, digits and `_` that begins with
a letter. A letter may be any letter of Unicode. In the body, `#{a}` is the item,
and `#{a.name}` is a path below it. The loop variable exists in the body only, not
in the list, in a join text or after the loop. It may not be a name that the
template already has, such as the name of an argument, nor the variable of a loop
around this one.

**The list** is exactly one placeholder, with or without a [placeholder
function](#placeholder-functions). A list gives its items. The absent value gives
no item, and any other value gives one item, itself: `#{author}` can be looped
over when the front matter writes a single author, and a map is one item. (An
author written as a text has no `name`; the body
`\IfValueTF{#{a.name}}{#{a.name}}{#{a}}` shows both forms.) A user definition
loops over a comma-separated argument: with the template
`\Foreach{k}{#{keys}}[join={; }]{\emph{#{k}}}`, the argument `{a, b}` gives "a; b".
A placeholder whose value is never a list, such as a mandatory argument, the body
or a key-value argument, is an error in the template. A definition can loop over
the list that a function makes of such a value.

**The keys** are an optional [key-value
argument](#key-value-arguments-and-comma-separated-arguments):

| key | what it does |
|---|---|
| `join` | the text between two items; empty by default |
| `join_last` | the text between the last two of three or more items; the text of `join` by default |
| `join_pair` | the text between the two items of a list of exactly two; the text of `join_last` by default, and otherwise that of `join` |
| `skip_blank` | written without a value: leaves out each item for which the body writes nothing |

So with `join={, }, join_last={ and }`, two items read "one and two", and three
items read "one, two and three". A join text is template content, in which every
placeholder that is available outside the loop may stand. Write it in braces,
which keep the spaces inside them: the spaces around a value without braces are
not part of it.

**Items left out.** By default, every item is written, also a blank one, and the
join texts stand between all of them. With `skip_blank`, an item is left out when
its copy of the body is empty or holds only comments, once the placeholders are
replaced and the conditionals have chosen. The join texts follow the items that
remain. For the list `[logic, '', sets]` in the declared field `keywords` (see
[Conditionals](#conditionals)):

| the loop | what it writes |
|---|---|
| `\Foreach{k}{#{keywords}}[join={, }]{#{k}}` | `logic, , sets` |
| `\Foreach{k}{#{keywords}}[join={, }, skip_blank]{#{k}}` | `logic, sets` |
| `\Foreach{k}{#{keywords}}[join={, }, skip_blank]{\emph{#{k}}}` | `logic, , sets`, because `\emph{}` is content |
| `\Foreach{k}{#{keywords}}[join={, }, skip_blank]{\notblank{#{k}}{\emph{#{k}}}{}}` | `logic, sets`, each emphasized |

Any condition on an item can be written in the body in this way, with a
conditional that writes nothing for the items to leave out.

**The body** is template content. It may hold a loop of its own, over a path below
the loop variable for instance:

```text
\Foreach{a}{#{author}}[join={; }]{#{a.name}\notblank{#{a.affiliation}}{ (\Foreach{b}{#{a.affiliation}}[join={, }]{#{b}})}{}}
```

This writes `Ada (X, Y); Bob` for an author Ada of the affiliations X and Y and an
author Bob without one. The copies of the body replace the loop without anything
around them, so a loop can write the items of a list environment:
`\begin{itemize}\Foreach{k}{#{keywords}}{\item #{k}}\end{itemize}`.

### Placeholder functions

A *placeholder function* computes a value from other values. The placeholder
`#[f]{a, b}` applies the function `f` to the values of `a` and `b` and stands for
what the function returns. A document writes its functions in JavaScript, in the
settings of the extension `jsuserdefs` (see [functions written in the
settings](crate::guide::command_line#functions-written-in-the-settings)). An
extension or a program can register functions of its own
([`FeatureBuilder::placeholder_function`](crate::core::registry::FeatureBuilder::placeholder_function)).
For instance:

```yaml
flm:
  use: [jsuserdefs]
  features:
    jsuserdefs:
      placeholder_functions:
        words: 'content => chars_text(content).split(" ")'
        fullname: '(given, family) => chars_text(given) + " " + chars_text(family).toUpperCase()'
    userdefs:
      macros:
        person:
          args: [{syntax: mandatory, name: given}, {syntax: mandatory, name: family}]
          content: '#[fullname]{given, family}'
        listed:
          args: [{syntax: mandatory, name: items}]
          content: '\Foreach{w}{#[words]{items}}[join={, }, join_last={ and }]{\emph{#{w}}}'
```

With this front matter, `\person{Ada}{Lovelace} likes \listed{one two three}.`
reads "Ada LOVELACE likes one, two and three.", with the three words emphasized.

A function receives a comma-separated argument as a list, and a key-value argument
as a map. For instance, with the function
`sorted: 'list => [...list].sort((a, b) => chars_text(a) < chars_text(b) ? -1 : 1)'`,
the template `\Foreach{k}{#[sorted]{keys}}[join={, }]{#{k}}` writes the items of the
comma-separated argument `keys` in alphabetical order.

- **The braces hold references**, separated by commas, and nothing else: not a
  constant, and not another placeholder. The whitespace around each reference is
  removed. The function receives their values in the order written. The list may
  be empty (`#[f]{}`).
- **The function receives the values and nothing else.** An argument of a user
  definition reaches it as content, whose characters or commands it can read, or as
  a list or a map of contents. An argument left out that has no default value
  reaches it as the absent value. In
  the heading of a theorem or the lead-in of a defined term, the title or the
  term reaches it as a node that points to the content of the document, whose
  characters the function cannot read. The function can return this node, and the
  content is shown at each place where the result writes it.
- **The result is a value as any other.** It is written (a text is never read as
  markup), tested by a conditional, or read by a loop:
  `\IfBooleanT{#[f]{a}}{…}`, `\Foreach{w}{#[f]{a}}{…}`. A list or a map can also be
  [given to a command](#lists-given-to-a-command) that reads a list, as in
  `\ref{#[f]{a}}`. One that stands where it would be written is the error
  `flm.userdefs.unwritable-value`. The
  template does not know beforehand what a function returns, so a path below a
  loop variable over the result is not checked when the registry is built, and a
  step that the value does not have gives the absent value.
- **What the bracket means.** A few names of the templates of the features accept
  data in the bracket: `#[Roman,bare]{number}` in the text written before the title
  of a heading writes the number in another number format, without the numbers of
  the parent counters. Where the braces hold one such name alone, the bracket is
  this data. In every other case, it is the name of a function. The bracket holds
  one name, and is not available inside verbatim content.
- **A function that does not exist**, as in `#[nofun]{a}`, is an error in the
  template (`flm.userdefs.bad-placeholder`).
- **A function that fails** is reported as an error at the use, with the name of
  the function and the text of its error
  (`flm.userdefs.placeholder-function-failed`). In a user definition and in a
  piece of the metadata, the placeholder then has the absent value, and the rest
  of the template is written. In the template of a number, a list label, a
  heading, the heading of a theorem or the lead-in of a term, the whole element is
  not written, and the error reported for it contains this message: the equation,
  the list, the heading, the theorem with its statement, or the term definition is
  missing. Where the template of a number fails, each reference that shows this
  number is missing too.
- **The item label of an unnumbered list takes no function.** With a function, the
  key `label` of an `itemize` is an error.

### The parsing modes a definition applies in

A user definition applies in the parsing modes it declares
([`DefinitionModes`](crate::lang::rewrites::userdefs::DefinitionModes)): text
mode, [mathematics](#mathematics) mode, or both, which is the default.
[`Definition::content`](crate::lang::rewrites::userdefs::Definition::content)
sets the template and leaves the modes unchanged;
[`Definition::text`](crate::lang::rewrites::userdefs::Definition::text) and
[`Definition::math`](crate::lang::rewrites::userdefs::Definition::math) set the
template and restrict the definition to that one mode. A user definition has one
template, so calling both of the latter keeps only the later call.

The user definition is *defined* in those modes and in no other: used in another
mode, its name is one the registry does not declare there, and the use site is
treated like any other unknown command. In running text, an unknown command is
reported and kept as written, so a math-only definition used there is reported as
an unknown command. Inside mathematics, an unknown command is accepted without a
report (see [Mathematics](#mathematics)), so a text-only `\ket` used inside
`\(…\)` is kept as the source text `\ket` and nothing is reported; in neither
case is the use site a definition without a template.

A user definition declared for both modes applies in each mode **where its
template parses**. A template holding a command available only in formulas, such
as `\lvert{#1}\rangle`, applies inside `\(…\)`; a use of it in running text is
the Error `flm.userdefs.bad-definition` reported at that use, and the document is
still rendered. Such a definition is reported when the registry is built only
when its template parses in neither mode, and a definition restricted to one mode
when its template does not parse in that mode
([`BadDefinition`](crate::lang::rewrites::userdefs::BadDefinition)); the
registry is still built, and each use site of the definition is reported (see
[errors in author definitions](#errors-in-author-definitions)).

A name that needs a different template in each mode is declared as two user
definitions, one for text mode only and one for mathematics mode only, side by
side in one configuration. Their modes do not overlap, so both apply, each in its
own mode. Two user definitions of one name that *do* apply in a common mode make the
registry build fail, since only one of them could apply there.

### Blocks and paragraph breaks

A user definition declares the [block role](#paragraphs) of what it produces
([`BlockRole`](crate::model::aspects::BlockRole)). The default is inline content;
a definition declared as a block is placed on its own between the paragraphs
around it, and an environment defined as a block lays out its body as blocks
rather than inline. A definition declared as a [displayed
item](#displayed-items) stays inside the paragraph around it, and an
environment defined so lays out its body inline. A blank line inside a template
divides the paragraph the use site is written in, because the template's content
is inserted in place of the use site, not wrapped in anything.

So a block environment `principle`, with one optional argument declared under
the name `name` and the template
`\textbf{Principle\IfValueT{#1}{ (#{name})}.} #{body}` turns

```text
Before.

\begin{principle}[Pythagoras]
The square of the hypotenuse.
\end{principle}

After.
```

into

```text
Before.

Principle (Pythagoras). The square of the hypotenuse.

After.
```

Theorems, lemmas and proofs are better written with the standard [theorem
environments](#theorems), which number them, label them and write their
heading.

### When a definition is expanded

A user definition states when it is expanded
([`ExpandPolicy`](crate::lang::rewrites::userdefs::ExpandPolicy)): per plan
(`PerPlan`), the default, or `Always`. An `Always` definition is expanded in the
document tree, before anything is rendered, for every output and in the `check`
workflow. A `PerPlan` definition is expanded in the same way for every output
except the recomposed LaTeX, and in the `check` workflow. The recomposed LaTeX
instead *keeps* its use sites in the tree and writes each as a use of the
definition, in text and inside mathematics alike, with the definition itself in
the output's style file (a *kept definition*; see
[`userdefs::kept`](crate::stdlib::features::userdefs::kept)).

A definition is written that way when its template *typesets* its arguments
(`see #1`, `\emph{#1}`), since LaTeX then puts each use's arguments where the
template puts them. A template that works on an argument's characters instead,
putting the argument into a link's address, into the target of a reference,
into a defined term or into code (`\href{https://doi.org/#1}{#1}`,
`\ref{sec:#1}`, `\term[#1]{…}`, `\verbcode{#1}`), needs characters that a use
supplies, so each of its use sites is written as its expansion there, as for an
`Always` definition, and nothing is reported. The few other definitions that
cannot be written as LaTeX definitions, such as one whose template holds a loop or
a placeholder function, or passes its argument to a command that a function of
`jsuserdefs` computes, are expanded there too; the [rendering
guide](crate::guide::rendering#when-a-definition-is-written-as-a-latex-definition)
lists them. A program may also ask for the use
sites of a `PerPlan` definition to be kept on any output and expanded only when
they are rendered, by preferring the definition's `instantiate-at-lowering`
rule ([`instantiate_at_lowering_rule`](crate::stdlib::features::userdefs::instantiate_at_lowering_rule)).
A template that declares a label cannot be instantiated this way either: its use
sites are the Error `flm.userdefs.kept-template-declares-point` on every output,
and only the expansion policy `Always` avoids it.

### Errors in author definitions

- A template that does not parse, or that refers to an argument the definition
  does not have, is reported **when the registry is built**
  ([`BadDefinition`](crate::lang::rewrites::userdefs::BadDefinition),
  [`BadPlaceholder`](crate::lang::rewrites::userdefs::BadPlaceholder)), once,
  rather than in every document that uses it. The user definition stays
  registered but has no template, so each of its use sites is kept as its
  literal text and reported. The same holds for a path that the value of its name
  cannot have, a function that does not exist, `\IfProvidedT/F/TF` on a
  placeholder that is not an argument or the body, a placeholder that is [the
  argument of a command without braces](#what-a-template-passes-on), and an invalid
  [loop](#loops) ([`BadForeach`](crate::lang::rewrites::userdefs::BadForeach)).
- A list or a map that a placeholder would write, or that a command cannot take
  ([`UnwritableValue`](crate::lang::rewrites::userdefs::UnwritableValue)), a text
  inside a formula where no feature declares a command for it
  ([`TextInFormula`](crate::lang::rewrites::userdefs::TextInFormula)) and a
  [placeholder function](#placeholder-functions) that fails
  ([`PlaceholderFunctionFailed`](crate::lang::rewrites::userdefs::PlaceholderFunctionFailed))
  are reported at the use site. Only the placeholder is left out, and the rest of
  the template is written.
- Content or a text that `\IfBooleanT/F/TF` tests and that is neither `true` nor
  `false` ([`BadTruthValue`](crate::lang::rewrites::userdefs::BadTruthValue)) is
  reported at the use site, and the test does not hold.
- User definitions that use each other without end stop at a depth limit
  ([`DEFAULT_RECURSION_LIMIT`](crate::lang::rewrites::userdefs::DEFAULT_RECURSION_LIMIT),
  32 nested expansions, which
  [`UserdefsConfig::recursion_limit`](crate::stdlib::features::userdefs::UserdefsConfig::recursion_limit)
  can change). The innermost use
  site is kept as its literal text and reported as one error
  ([`RecursionLimit`](crate::lang::rewrites::userdefs::RecursionLimit)).
- Two user definitions of the same callable kind and name refuse the registry
  build when they apply in a common parsing mode, and so does a user definition
  that claims a name another feature already declares in a mode it applies in,
  unless it is marked as explicitly replacing that declaration
  ([`Definition::overriding`](crate::lang::rewrites::userdefs::Definition::overriding)).
  A name that the other feature declares *weakly*, as the math processors
  `math-mathjax` and `math-techxt` declare the commands of their notation, needs
  no mark: the user definition applies in place of the weak declaration (see
  [Weak declarations](crate::lang::mint::ElementDef::weak)).

### Differences from the Python implementation

This template language is the one the Python implementation of FLM calls
`substmacros`. Every difference an author can observe is recorded in the
migration guide's section on user definitions ([migrating from Python
FLM](crate::guide::python_flm_migration)); this chapter states the language's
rules on their own.

## Unknown macros and environments

A command no feature declares is an error, and the document is still rendered:
the parse keeps the command as written and reports it once, where it is written.

```text
Text with \nope, and an unknown environment:

\begin{nope}a body

second paragraph\end{nope}

more text.
```

```text
Text with \nope, and an unknown environment:

\begin{nope}
a body

second paragraph
\end{nope}

more text.
```

- An **unknown macro** becomes a node of the element
  [`flm.unknown.macro`](crate::lang::structural::UNKNOWN_MACRO), and the parse
  reports the Error
  [`UnresolvableCommand`](crate::techy::core::constructs::UnresolvableCommand).
  It takes no argument, since nothing is known about its syntax, so what follows
  it is read as ordinary content, and it is inline. The text backend prints it
  back as written, `\nope`
  ([`UnknownMacroRule`](crate::stdlib::backends::lowering::UnknownMacroRule)).
  The usual whitespace rule still applies: the space after the name is part of
  the macro, so `\nope and` prints as `\nopeand`.
- An **unknown environment** becomes a node of the element
  [`flm.unknown.environment`](crate::lang::structural::UNKNOWN_ENVIRONMENT), and
  the parse reports the Error
  [`UnknownEnvironment`](crate::techy::latexlike::UnknownEnvironment). Its body
  *is* read, as blocks, and ends at its own `\end{name}`; the node is a block of
  its own. The text backend prints the `\begin` and `\end` lines around the body
  ([`UnknownEnvironmentRule`](crate::stdlib::backends::lowering::UnknownEnvironmentRule)).

Each occurrence raises exactly one diagnostic: a paragraph break inside an
unknown environment's body, or content that follows an unknown macro, adds no
further one. These two elements are among the *structural elements* (the
elements of the node shapes no feature declares; see
[`StructuralElements`](crate::lang::structural::StructuralElements) and
[structural elements](crate::guide::concepts_overview#structural-elements)). Inside
[mathematics](#mathematics) the rule is different: the mathematics feature
accepts an unknown name there first, without a report, and no error is raised.

One other message can appear in place of content. If a program registers an
element for which the backend it renders to has no lowering rule (the rule that says how
a backend writes an element; see
[`LoweringRule`](crate::core::lowering::LoweringRule)), and the
program asked for that element to be accepted as unrenderable rather than
refused (an *accepted unrenderable element*; see
[`PlanRequest::unsupported`](crate::core::plan::PlanRequest::unsupported)), the
text backend prints `[unsupported: <element name>]` and reports one error
([`UnsupportedElement`](crate::stdlib::backends::lowering::UnsupportedElement)).
That is a mismatch between a program's features and its backend, which a
document cannot cause on its own; without that permission the whole rendering is
refused before any document is read, with a message giving the element that has
no lowering rule.

## Markup not yet available

The library provides no markup today for the following; where a document needs
one of them now, the way to add it is a feature of one's own (see [the extension
guide](crate::guide::extending)):

- the numbering of anything but headings, equations, list items, xnotes,
  theorems, floats and cited works (described under [numbered
  headings](#numbered-headings), [inside a display-math
  environment](#inside-a-display-math-environment), [lists](#lists),
  [xnotes](#xnotes), [theorems](#theorems), [floats](#floats) and
  [citations](#citations));
- links to anything other than a labeled reference point in the same document
  or an address outside it (see [hyperlinks](#hyperlinks));
- a configuration block inside the document: the parsing settings, the
  typographic substitutions and the user definitions are all fixed by the
  program that builds the registry.