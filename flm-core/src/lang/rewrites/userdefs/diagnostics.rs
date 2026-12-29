//! This module defines the conditions that the template compiler reports when it
//! compiles the templates of a user definition, and that the [expand
//! pass](super::expand) reports when it expands the use sites of user
//! definitions. (A [condition](crate::guide::concepts_overview#diagnostics) is
//! the typed body of a diagnostic.)
//!
//! - [`BadPlaceholder`] (`flm.userdefs.bad-placeholder`): a placeholder of a
//!   template is invalid, or it has no value at a use site.
//! - [`BadForeach`] (`flm.userdefs.bad-foreach`): a loop `\Foreach` of a template is
//!   invalid.
//! - [`BadDefinition`] (`flm.userdefs.bad-definition`): a user definition is
//!   invalid, or the expand pass cannot expand a use site of a definition.
//! - [`RecursionLimit`] (`flm.userdefs.recursion-limit`): an expansion would
//!   exceed the limit on nested expansions.
//! - [`UnwritableValue`] (`flm.userdefs.unwritable-value`): a placeholder stands
//!   where its value is written, and the value is a list or a map that has no
//!   written form and that the place does not accept.
//! - [`TextInFormula`] (`flm.userdefs.text-in-formula`): a placeholder stands in
//!   a formula, its value is a text or a truth value, and the language has no
//!   command that holds such a text.
//! - [`BadTruthValue`] (`flm.userdefs.bad-truth-value`): a conditional `\IfBoolean…` tests
//!   a text that is not a truth value.
//! - [`PlaceholderFunctionFailed`] (`flm.userdefs.placeholder-function-failed`): a
//!   placeholder function returns an error.
//! - [`ExpansionFailed`] (`flm.userdefs.expansion-failed`): the expand pass
//!   fails and returns no tree.
//!
//! When the template compiler ([`compile`](super::compile)) finds a problem in
//! the templates of a definition, it refuses the definition and returns the
//! diagnostics as its error. The expand pass then reports each use site of this
//! definition with `flm.userdefs.bad-definition`. When the expand pass finds a
//! problem at a use site, it replaces the use site by its literal source text
//! and expands the rest of the tree. [`UnwritableValue`], [`TextInFormula`],
//! [`BadTruthValue`] and [`PlaceholderFunctionFailed`] are the exceptions, and the rest of
//! the template is written. For [`BadTruthValue`], the test does not hold. For the other
//! three, only the placeholder, or a part of its value, has no replacement.
//!
//! [`BadPlaceholder`], [`BadForeach`] and [`BadDefinition`] contain a *problem* value
//! ([`PlaceholderProblem`], [`ForeachProblem`], [`DefinitionProblem`]), which describes what is
//! wrong. Each problem has a message of its own. In the diagnostic data, a
//! problem is a map that contains a stable `kind` token, such as `out-of-range`,
//! and the fields of the problem. The data does not contain the text of the
//! message, so a program or a test that checks the data does not depend on the
//! wording.

use std::fmt;

use techy::error::{DiagnosticInfo, DiagnosticValue, ToDiagnosticValue};
use techy::latexlike::Mode;

/// The error that is reported when an expansion of a user definition would
/// exceed the limit on nested expansions (`flm.userdefs.recursion-limit`).
///
/// The expansion of a use site can contain further use sites, from the template
/// or from an argument, and the [expand pass](super::expand) expands these in
/// turn, one level deeper. The maximum number of levels is the value of
/// [`ExpandOptions::recursion_limit`](super::ExpandOptions::recursion_limit),
/// which is [`DEFAULT_RECURSION_LIMIT`](super::DEFAULT_RECURSION_LIMIT) (32) by
/// default. Typically, an expansion exceeds the limit when the template of a
/// definition contains a use of the same definition, directly or through other
/// definitions.
///
/// The expand pass reports this error at the use site whose expansion would
/// exceed the limit. The pass replaces this use site by its literal source text
/// and expands the rest of the tree.
///
/// This limit is separate from the [recursion guard](crate::lang::guard), which
/// limits the nesting depth of the nodes of a tree.
#[derive(Debug, Clone, PartialEq, Eq, DiagnosticInfo)]
#[diagnostic(
    id = "flm.userdefs.recursion-limit",
    message = "Recursion limit reached ({limit} levels) while expanding ‘{name}’"
)]
pub struct RecursionLimit {
    /// The definition whose use site the expand pass did not expand, as an
    /// author writes it (`\foo`).
    pub name: String,
    /// The limit on nested expansions that applies.
    pub limit: usize,
}

/// The problem with a placeholder of a template, as reported by a
/// [`BadPlaceholder`] diagnostic.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PlaceholderProblem {
    /// A numbered placeholder whose number designates no argument: the number is
    /// zero or larger than `arity`.
    OutOfRange {
        /// The number of arguments that a numbered placeholder can refer to: the
        /// number of declared arguments minus the
        /// [argument number offset](super::Definition::argument_number_offset) of
        /// the definition.
        arity: usize,
    },
    /// A placeholder that begins with no name that the template may use, such as
    /// `#{titel}`. These names are the names of the arguments and the names whose
    /// values a feature or an expansion hook computes
    /// ([`PlaceholderVocabulary`](super::PlaceholderVocabulary)).
    UnknownName,
    /// The problem [`UnknownName`](PlaceholderProblem::UnknownName) in a template
    /// whose vocabulary says what a reference may be
    /// ([`PlaceholderVocabulary::accepted`](super::PlaceholderVocabulary#structfield.accepted)).
    NotInSet {
        /// What a reference may be (`a path into a declared metadata field`).
        set: String,
    },
    /// A placeholder that begins with a loop variable and stands outside the body of its
    /// loop: in the list or in a join text of the `\Foreach`, before it or after it.
    OutsideLoop {
        /// The loop variable (`a`).
        variable: String,
    },
    /// A placeholder with a path, such as `#{author.0.email}`, in which one step leads
    /// to no value that the [shape](super::Shape) of the name admits: a step below
    /// content, a text, a number or a truth value, a key that the map does not have, or a
    /// step below a list that is not a [position](super::position_of).
    InvalidStep {
        /// The name that the placeholder begins with (`author`).
        name: String,
        /// The steps between the name and the invalid step (`0`), all of which are
        /// admitted.
        admitted: Vec<String>,
        /// The invalid step (`email`).
        step: String,
    },
    /// A conditional `\IfProvidedT`, `\IfProvidedF` or `\IfProvidedTF` that tests a
    /// placeholder that is neither an argument nor the body.
    NotAnArgument {
        /// The conditional, as an author writes it (`\IfProvidedTF`).
        conditional: String,
    },
    /// A `#{body}` placeholder in a template whose definition has no body. Only an
    /// environment has a body.
    NoBody,
    /// A placeholder such as `#[f]{a, b}` whose brackets hold no name of a
    /// [placeholder function](super::PlaceholderFunction) of the language. The
    /// brackets hold the name of a function wherever they are not the
    /// [substitution argument](super::template::ExtraPlaceholder::substitution) of the one
    /// reference between the braces.
    UnknownFunction {
        /// The text between the brackets; empty for `#[]{a}`.
        function: String,
    },
    /// A placeholder with a function whose braces contain an empty reference: one is
    /// missing before the first comma, between two commas or after the last comma, as in
    /// `#[f]{a,}`. Braces that contain nothing (`#[f]{}`) give the function no value and
    /// are valid.
    MissingReference,
    /// A placeholder, or the escape `##`, that is the argument of a command and does not stand
    /// in braces, as in `\textbf#1`; write `\textbf{#1}`.
    MissingBraces {
        /// The placeholder as written (`#1`, `#{title}`, `#[f]{a, b}`).
        placeholder: String,
        /// The command, as an author writes it (`\textbf`).
        command: String,
    },
    /// A placeholder that cannot be given a value at a use site. This happens in
    /// two cases:
    ///
    /// - The [placeholder bindings](super::PlaceholderBindings) of the use site
    ///   return [`PlaceholderValue::Unresolvable`](super::PlaceholderValue::Unresolvable)
    ///   for the placeholder. For instance, the template refers to a name of
    ///   [`Definition::extra_placeholders`](super::Definition::extra_placeholders),
    ///   and the expansion hook of the definition does not compute this name.
    /// - The placeholder is part of content that an expansion hook built. The
    ///   expand pass gives values only to the placeholders of a compiled
    ///   template.
    ///
    /// An argument that the author leaves out at a use site does not cause this
    /// problem: the expand pass replaces its placeholder by the default value of
    /// the argument, or by nothing.
    Unresolvable,
    /// A default value of an argument that refers to itself, directly or through
    /// the default values of other arguments.
    DefaultCycle,
}

impl PlaceholderProblem {
    /// Returns the token that identifies the problem in diagnostic data, such as
    /// `out-of-range`. The token is stable, so a program or a test can match on
    /// it.
    pub fn kind(&self) -> &'static str {
        match self {
            PlaceholderProblem::OutOfRange { .. } => "out-of-range",
            PlaceholderProblem::UnknownName => "unknown-name",
            PlaceholderProblem::NotInSet { .. } => "not-in-set",
            PlaceholderProblem::OutsideLoop { .. } => "outside-loop",
            PlaceholderProblem::InvalidStep { .. } => "invalid-step",
            PlaceholderProblem::NotAnArgument { .. } => "not-an-argument",
            PlaceholderProblem::NoBody => "no-body",
            PlaceholderProblem::UnknownFunction { .. } => "unknown-function",
            PlaceholderProblem::MissingReference => "missing-reference",
            PlaceholderProblem::MissingBraces { .. } => "missing-braces",
            PlaceholderProblem::Unresolvable => "unresolvable",
            PlaceholderProblem::DefaultCycle => "default-cycle",
        }
    }
}

/// In diagnostic data, a problem is a map that contains the
/// [`kind`](PlaceholderProblem::kind) token and the fields of the problem, each under
/// its name.
impl ToDiagnosticValue for PlaceholderProblem {
    fn to_diagnostic_value(&self) -> DiagnosticValue {
        let mut fields = vec![(String::from("kind"), self.kind().to_diagnostic_value())];
        match self {
            PlaceholderProblem::OutOfRange { arity } => {
                fields.push((String::from("arity"), arity.to_diagnostic_value()));
            }
            PlaceholderProblem::NotInSet { set } => fields.push((String::from("set"), set.to_diagnostic_value())),
            PlaceholderProblem::OutsideLoop { variable } => {
                fields.push((String::from("variable"), variable.to_diagnostic_value()));
            }
            PlaceholderProblem::InvalidStep { name, admitted, step } => {
                fields.push((String::from("name"), name.to_diagnostic_value()));
                fields.push((String::from("admitted"), admitted.to_diagnostic_value()));
                fields.push((String::from("step"), step.to_diagnostic_value()));
            }
            PlaceholderProblem::NotAnArgument { conditional } => {
                fields.push((String::from("conditional"), conditional.to_diagnostic_value()));
            }
            PlaceholderProblem::UnknownFunction { function } => {
                fields.push((String::from("function"), function.to_diagnostic_value()));
            }
            PlaceholderProblem::MissingBraces { placeholder, command } => {
                fields.push((String::from("placeholder"), placeholder.to_diagnostic_value()));
                fields.push((String::from("command"), command.to_diagnostic_value()));
            }
            PlaceholderProblem::UnknownName
            | PlaceholderProblem::NoBody
            | PlaceholderProblem::MissingReference
            | PlaceholderProblem::Unresolvable
            | PlaceholderProblem::DefaultCycle => {}
        }
        DiagnosticValue::Map(fields)
    }
}

/// The error that is reported when a placeholder of a template is invalid or has
/// no value (`flm.userdefs.bad-placeholder`).
///
/// The field [`reason`](BadPlaceholder::reason) contains the problem with the
/// placeholder. The template compiler reports every problem except
/// [`Unresolvable`](PlaceholderProblem::Unresolvable) when it compiles the
/// template ([`compile_template`](super::compile_template), or
/// [`compile`](super::compile) for the templates of a user definition). For a
/// user definition, the compilation takes place when the registry is built. The
/// compiler then refuses the definition, and the [expand pass](super::expand)
/// reports each use site of the definition with `flm.userdefs.bad-definition`.
///
/// The expand pass reports the problem
/// [`Unresolvable`](PlaceholderProblem::Unresolvable) at a use site, and
/// replaces this use site by its literal source text.
#[derive(Debug, Clone, PartialEq, Eq, DiagnosticInfo)]
#[diagnostic(id = "flm.userdefs.bad-placeholder")]
pub struct BadPlaceholder {
    /// The definition whose template contains the placeholder, as an author
    /// writes it (`\foo`).
    pub name: String,
    /// The placeholder as written in the template, without the `#`, the braces
    /// and any substitution argument (`1`, `body`, `title`, `author.0.name`). For
    /// a problem of a reference given to a function, this reference; for any other
    /// problem of a placeholder with a function, the brackets and the braces
    /// (`[f]{a, b}`). `#` for the escape `##`.
    pub reference: String,
    /// What is wrong with the placeholder.
    pub reason: PlaceholderProblem,
}

impl fmt::Display for BadPlaceholder {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let BadPlaceholder { name, reference, reason } = self;
        match reason {
            PlaceholderProblem::OutOfRange { arity: 0 } => write!(
                f,
                "Invalid argument number ‘#{reference}’: ‘{name}’ has no numbered arguments"
            ),
            PlaceholderProblem::OutOfRange { arity: 1 } => write!(
                f,
                "Invalid argument number ‘#{reference}’: ‘{name}’ has only argument number ‘#1’"
            ),
            PlaceholderProblem::OutOfRange { arity } => write!(
                f,
                "Invalid argument number ‘#{reference}’: ‘{name}’ has arguments ‘#1’..‘#{arity}’"
            ),
            PlaceholderProblem::UnknownName => write!(
                f,
                "Invalid argument or placeholder name ‘#{reference}’ in ‘{name}’"
            ),
            PlaceholderProblem::NotInSet { set } => write!(
                f,
                "Invalid placeholder name ‘#{reference}’ in ‘{name}’ (accepted: {set})"
            ),
            PlaceholderProblem::OutsideLoop { variable } => write!(
                f,
                "Invalid placeholder ‘#{reference}’ in ‘{name}’: the loop variable ‘{variable}’ may be \
                 used only in the body of its ‘\\Foreach’"
            ),
            PlaceholderProblem::InvalidStep { name, admitted, step } => {
                let above = std::iter::once(name).chain(admitted).map(String::as_str).collect::<Vec<_>>();
                write!(
                    f,
                    "Invalid placeholder ‘#{reference}’ in ‘{name}’: ‘#{}’ has no key or position ‘{step}’",
                    above.join("."),
                    name = self.name
                )
            }
            PlaceholderProblem::NotAnArgument { conditional } => write!(
                f,
                "Invalid placeholder ‘#{reference}’ for ‘{conditional}’ in ‘{name}’ (accepted: an \
                 argument or ‘#body’)"
            ),
            PlaceholderProblem::NoBody => write!(
                f,
                "Invalid placeholder ‘#{reference}’; ‘{name}’ has no body"
            ),
            PlaceholderProblem::UnknownFunction { function } if function.is_empty() => {
                write!(f, "Missing function name in placeholder ‘#{reference}’ in ‘{name}’")
            }
            PlaceholderProblem::UnknownFunction { function } => write!(
                f,
                "Unknown function ‘{function}’ in placeholder ‘#{reference}’ in ‘{name}’"
            ),
            PlaceholderProblem::MissingReference => write!(
                f,
                "Missing argument or placeholder name before or after a comma in placeholder \
                 ‘#{reference}’ in ‘{name}’"
            ),
            PlaceholderProblem::MissingBraces { placeholder, command } => write!(
                f,
                "Missing braces around placeholder ‘{placeholder}’ in argument of ‘{command}’"
            ),
            PlaceholderProblem::Unresolvable => write!(
                f,
                "No value for argument or placeholder ‘#{reference}’ in the definition of ‘{name}’"
            ),
            PlaceholderProblem::DefaultCycle => write!(
                f,
                "Cyclic recursion in default argument values for argument or placeholder \
                 ‘#{reference}’ in the definition of ‘{name}’"
            ),
        }
    }
}

/// The problem with a loop `\Foreach` of a template, as reported by a [`BadForeach`]
/// diagnostic.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ForeachProblem {
    /// A loop variable that is not made of letters, digits and `_`, or that does not begin
    /// with a letter.
    InvalidVariable {
        /// The loop variable as written; empty for `\Foreach{}`.
        variable: String,
    },
    /// A loop variable that is a name of the template's
    /// [vocabulary](super::PlaceholderVocabulary), such as the name of an argument.
    VariableIsPlaceholder {
        /// The loop variable.
        variable: String,
    },
    /// A loop variable that is also the variable of a loop around this one.
    VariableOfEnclosingLoop {
        /// The loop variable.
        variable: String,
    },
    /// A list argument that is not exactly one placeholder, whitespace and comments aside.
    ListNotPlaceholder {
        /// The list argument as written, without its braces.
        list: String,
    },
    /// A list argument whose placeholder never has a list as its value, by its
    /// [shape](super::Shape::items).
    NotAList {
        /// The list argument as written, without its braces (`#{title}`).
        list: String,
    },
    /// A key that `\Foreach` does not have.
    UnknownKey {
        /// The text of the key, or the key as written where it is not made of characters, as in
        /// `\emph{join}`.
        key: String,
    },
    /// A key without a value that needs one, such as `join`.
    MissingValue {
        /// The key.
        key: String,
    },
    /// A value given to the flag `skip_blank`.
    ValueNotAccepted {
        /// The key.
        key: String,
    },
}

impl ForeachProblem {
    /// Returns the token that identifies the problem in diagnostic data, such as
    /// `not-a-list`. The token is stable, so a program or a test can match on it.
    pub fn kind(&self) -> &'static str {
        match self {
            ForeachProblem::InvalidVariable { .. } => "invalid-variable",
            ForeachProblem::VariableIsPlaceholder { .. } => "variable-is-placeholder",
            ForeachProblem::VariableOfEnclosingLoop { .. } => "variable-of-enclosing-loop",
            ForeachProblem::ListNotPlaceholder { .. } => "list-not-placeholder",
            ForeachProblem::NotAList { .. } => "not-a-list",
            ForeachProblem::UnknownKey { .. } => "unknown-key",
            ForeachProblem::MissingValue { .. } => "missing-value",
            ForeachProblem::ValueNotAccepted { .. } => "value-not-accepted",
        }
    }
}

/// In diagnostic data, a problem is a map that contains the
/// [`kind`](ForeachProblem::kind) token and the field of the problem under its name:
/// `variable`, `list` or `key`.
impl ToDiagnosticValue for ForeachProblem {
    fn to_diagnostic_value(&self) -> DiagnosticValue {
        let (field, value) = match self {
            ForeachProblem::InvalidVariable { variable }
            | ForeachProblem::VariableIsPlaceholder { variable }
            | ForeachProblem::VariableOfEnclosingLoop { variable } => ("variable", variable),
            ForeachProblem::ListNotPlaceholder { list } | ForeachProblem::NotAList { list } => ("list", list),
            ForeachProblem::UnknownKey { key }
            | ForeachProblem::MissingValue { key }
            | ForeachProblem::ValueNotAccepted { key } => ("key", key),
        };
        DiagnosticValue::Map(vec![
            (String::from("kind"), self.kind().to_diagnostic_value()),
            (String::from(field), value.to_diagnostic_value()),
        ])
    }
}

/// The error that is reported when a loop `\Foreach` of a template is invalid
/// (`flm.userdefs.bad-foreach`).
///
/// The template compiler reports it when it compiles the template, as it reports
/// [`BadPlaceholder`]: for a user definition, when the registry is built. A template with
/// such a loop is refused. A wrong reference in a loop, such as a path below the loop
/// variable that the items do not have, is a [`BadPlaceholder`].
#[derive(Debug, Clone, PartialEq, Eq, DiagnosticInfo)]
#[diagnostic(id = "flm.userdefs.bad-foreach")]
pub struct BadForeach {
    /// The definition whose template contains the loop, as an author writes it (`\foo`).
    pub name: String,
    /// What is wrong with the loop.
    pub reason: ForeachProblem,
}

impl fmt::Display for BadForeach {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let BadForeach { name, reason } = self;
        match reason {
            ForeachProblem::InvalidVariable { variable } if variable.is_empty() => {
                write!(f, "Missing loop variable for ‘\\Foreach’ in ‘{name}’")
            }
            ForeachProblem::InvalidVariable { variable } => write!(
                f,
                "Invalid loop variable ‘{variable}’ for ‘\\Foreach’ in ‘{name}’: a loop variable must \
                 begin with a letter and contain only letters, digits and ‘_’"
            ),
            ForeachProblem::VariableIsPlaceholder { variable } => write!(
                f,
                "Invalid loop variable ‘{variable}’ for ‘\\Foreach’ in ‘{name}’: ‘#{variable}’ is already \
                 an argument or placeholder name"
            ),
            ForeachProblem::VariableOfEnclosingLoop { variable } => write!(
                f,
                "Invalid loop variable ‘{variable}’ for ‘\\Foreach’ in ‘{name}’: an enclosing ‘\\Foreach’ \
                 has the same loop variable"
            ),
            ForeachProblem::ListNotPlaceholder { list } if list.is_empty() => {
                write!(f, "Missing list for ‘\\Foreach’ in ‘{name}’")
            }
            ForeachProblem::ListNotPlaceholder { list } => write!(
                f,
                "Invalid list ‘{list}’ for ‘\\Foreach’ in ‘{name}’: the list must be exactly one placeholder"
            ),
            ForeachProblem::NotAList { list } => write!(
                f,
                "Invalid list ‘{list}’ for ‘\\Foreach’ in ‘{name}’: the value of this placeholder is not a list"
            ),
            ForeachProblem::UnknownKey { key } => write!(
                f,
                "Unknown key ‘{key}’ for ‘\\Foreach’ in ‘{name}’ (accepted: ‘join’, ‘join_last’, \
                 ‘join_pair’, ‘skip_blank’)"
            ),
            ForeachProblem::MissingValue { key } => write!(
                f,
                "Missing value for key ‘{key}’ of ‘\\Foreach’ in ‘{name}’: use the syntax ‘{key}={{…}}’"
            ),
            ForeachProblem::ValueNotAccepted { key } => {
                write!(f, "Key ‘{key}’ of ‘\\Foreach’ in ‘{name}’ does not accept a value")
            }
        }
    }
}

/// The problem with a user definition, as reported by a [`BadDefinition`]
/// diagnostic.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DefinitionProblem {
    /// The definition has no template (its field `content` is `None`).
    NoTemplate,
    /// A use site of a definition that has no compiled templates. This is the
    /// case when the template compiler refused the definition during the build
    /// of the registry; the compiler reported the problems of the definition
    /// then, with the diagnostics of the registry build. This is also the case
    /// when the expand pass runs before the compilation of the templates.
    NotCompiled,
    /// A use site in a parsing mode in which the template of the definition did
    /// not parse. A definition whose modes are
    /// [`DefinitionModes::Both`](super::DefinitionModes::Both) applies in each
    /// mode in which its template parses. If the template parses in one mode
    /// only, a use site in the other mode has this problem.
    NotInForceInMode {
        /// The parsing mode of the use site.
        mode: Mode,
    },
    /// A default value for an argument that the definition does not have. The
    /// key of a default value must be the name of an argument, or the number
    /// with which a template refers to the argument, as in `"1"` for `#1`.
    UnknownDefault {
        /// The key of the default value.
        key: String,
    },
    /// A default value that contains, outside braces, the closing delimiter of its
    /// argument, such as `a]b` for an argument written `[…]`. This applies to an argument
    /// whose value is not content
    /// ([`FlmArgumentParser::value_reader`](crate::lang::mint::FlmArgumentParser::value_reader)):
    /// its default value is read as the argument is read in a use.
    DefaultClosedEarly {
        /// The default value as the definition writes it.
        value: String,
        /// The closing delimiter.
        delimiter: char,
    },
    /// [`TemplateLanguage::new`](super::TemplateLanguage::new) failed to build
    /// the template language: [minting](crate::lang::mint) the declarations of
    /// the conditionals and of the loop failed.
    /// These declarations are constants of the [`template`](super::template)
    /// module, so this problem is not expected to occur.
    Minting {
        /// The minting error, as text.
        detail: String,
    },
    /// The parse of a template returned no tree. For instance, the template is
    /// nested more deeply than the [recursion guard](crate::lang::guard) allows.
    /// A syntax error in a template does not cause this problem: the parse
    /// reports it with a diagnostic of its own and returns a tree.
    ParseFailed {
        /// The parse failure, as text.
        detail: String,
    },
    /// A placeholder that refers to a *tack-on argument* of the definition. A
    /// tack-on argument absorbs the field macros that the author writes at its
    /// position in a call, such as the `\label{…}` in
    /// `\thm{Euclid}\label{thm:euclid}` (see
    /// [fields](crate::guide::concepts_overview#fields-data-a-construct-reads)).
    ///
    /// The arguments of a definition may include a tack-on argument, but the
    /// template and the default values of the definition may not refer to it.
    /// The absorbed macros are whole commands, and they have no meaning as the
    /// content of a placeholder.
    TackOnPlaceholder {
        /// The placeholder as written in the template, without the `#` and the
        /// braces (`2`, `fields`).
        reference: String,
    },
}

impl DefinitionProblem {
    /// Returns the token that identifies the problem in diagnostic data, such as
    /// `unknown-default`. The token is stable, so a program or a test can match
    /// on it.
    pub fn kind(&self) -> &'static str {
        match self {
            DefinitionProblem::NoTemplate => "no-template",
            DefinitionProblem::NotCompiled => "not-compiled",
            DefinitionProblem::NotInForceInMode { .. } => "not-in-force-in-mode",
            DefinitionProblem::UnknownDefault { .. } => "unknown-default",
            DefinitionProblem::DefaultClosedEarly { .. } => "default-closed-early",
            DefinitionProblem::Minting { .. } => "minting",
            DefinitionProblem::ParseFailed { .. } => "parse-failed",
            DefinitionProblem::TackOnPlaceholder { .. } => "tack-on-placeholder",
        }
    }
}

/// In diagnostic data, a problem is a map that contains the
/// [`kind`](DefinitionProblem::kind) token and the fields of the problem, each under
/// its name. The data contains the parsing mode `mode` as `text` or `math`.
impl ToDiagnosticValue for DefinitionProblem {
    fn to_diagnostic_value(&self) -> DiagnosticValue {
        let mut fields = vec![(String::from("kind"), self.kind().to_diagnostic_value())];
        match self {
            DefinitionProblem::UnknownDefault { key } => {
                fields.push((String::from("key"), key.to_diagnostic_value()));
            }
            DefinitionProblem::DefaultClosedEarly { value, delimiter } => {
                fields.push((String::from("value"), value.to_diagnostic_value()));
                fields.push((String::from("delimiter"), delimiter.to_string().to_diagnostic_value()));
            }
            DefinitionProblem::Minting { detail } | DefinitionProblem::ParseFailed { detail } => {
                fields.push((String::from("detail"), detail.to_diagnostic_value()));
            }
            DefinitionProblem::TackOnPlaceholder { reference } => {
                fields.push((String::from("reference"), reference.to_diagnostic_value()));
            }
            DefinitionProblem::NotInForceInMode { mode } => {
                fields.push((String::from("mode"), mode_token(*mode).to_diagnostic_value()));
            }
            DefinitionProblem::NoTemplate | DefinitionProblem::NotCompiled => {}
        }
        DiagnosticValue::Map(fields)
    }
}

/// Returns the token for a parsing mode in diagnostic data: `math` for math mode,
/// and `text` otherwise. These are the tokens of
/// [`DefinitionModes::token`](super::DefinitionModes::token).
fn mode_token(mode: Mode) -> &'static str {
    match mode {
        Mode::Math => "math",
        _ => "text",
    }
}

/// Returns the phrase with which a message refers to a parsing mode: `math mode`
/// or `text mode`.
fn mode_phrase(mode: Mode) -> &'static str {
    match mode {
        Mode::Math => "math mode",
        _ => "text mode",
    }
}


/// The error that is reported when a user definition is invalid, or when the
/// expand pass cannot expand a use site of a definition (id
/// `flm.userdefs.bad-definition`).
///
/// The field [`problem`](BadDefinition::problem) contains the problem with the
/// definition. The template compiler ([`compile`](super::compile)) reports most
/// problems when it compiles the templates of the definition. For a user
/// definition, the compilation takes place when the registry is built. The
/// compiler then refuses the definition: the definition remains in the registry
/// without compiled templates, and the build of the registry continues.
///
/// [`UserDefinition`](super::UserDefinition) reports two problems at a use site,
/// during the [expand pass](super::expand):
/// [`NotCompiled`](DefinitionProblem::NotCompiled), for a use of a refused
/// definition, and [`NotInForceInMode`](DefinitionProblem::NotInForceInMode),
/// for a use in a parsing mode in which the template of the definition did not
/// parse. The expand pass then replaces the use site by its literal source
/// text.
#[derive(Debug, Clone, PartialEq, Eq, DiagnosticInfo)]
#[diagnostic(id = "flm.userdefs.bad-definition")]
pub struct BadDefinition {
    /// The definition, as an author writes it (`\foo`).
    pub name: String,
    /// What is wrong with the definition.
    pub problem: DefinitionProblem,
}

impl fmt::Display for BadDefinition {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let BadDefinition { name, problem } = self;
        match problem {
            DefinitionProblem::NoTemplate => {
                write!(f, "Missing definition template for ‘{name}’")
            }
            DefinitionProblem::NotCompiled => write!(
                f,
                "Failed to compile definition of ‘{name}’"
            ),
            DefinitionProblem::NotInForceInMode { mode } => write!(
                f,
                "Definition of ‘{name}’ fails to parse in {}",
                mode_phrase(*mode)
            ),
            DefinitionProblem::UnknownDefault { key } => write!(
                f,
                "Default value given for invalid argument ‘{key}’ in definition of ‘{name}’"
            ),
            DefinitionProblem::DefaultClosedEarly { value, delimiter } => write!(
                f,
                "Invalid default value ‘{value}’ in the definition of ‘{name}’: unexpected ‘{delimiter}’"
            ),
            DefinitionProblem::Minting { detail } => write!(
                f,
                "Failed to build the template language for the definition of ‘{name}’: {detail}"
            ),
            DefinitionProblem::ParseFailed { detail } => write!(
                f,
                "{detail} [in the definition of ‘{name}’]"
            ),
            DefinitionProblem::TackOnPlaceholder { reference } => write!(
                f,
// ### Problem: this should not be a diagnostic. TackOnPlaceholder is a specific argument type. The BadDefinition diagnostic should know nothing about specific argument types.
                "Invalid placeholder ‘#{reference}’ in the definition of ‘{name}’: \
                 a template may not refer to a tack-on argument"
            ),
        }
    }
}

/// The place that a list or a map may not take, as reported by an [`UnwritableValue`]
/// diagnostic.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum UnwritablePlace {
    /// The place of the placeholder, where its value is shown.
    Shown,
    /// The entries of a comma-separated argument, whose placeholder has a map as its value.
    CommaList,
    /// One entry of an argument that is a list, as an item of the value of the placeholder.
    Item {
        /// The position of the item in the list, counting from zero.
        position: usize,
    },
    /// The value of a key of a key-value argument, as the value of this key in the value of the
    /// placeholder. The argument does not declare such a value for the key.
    Key {
        /// The key.
        key: String,
    },
}

impl UnwritablePlace {
    /// Returns the token that identifies the place in diagnostic data, such as
    /// `comma-list`. The token is stable, so a program or a test can match on it.
    pub fn kind(&self) -> &'static str {
        match self {
            UnwritablePlace::Shown => "shown",
            UnwritablePlace::CommaList => "comma-list",
            UnwritablePlace::Item { .. } => "item",
            UnwritablePlace::Key { .. } => "key",
        }
    }
}

/// In diagnostic data, a place is a map that contains the
/// [`kind`](UnwritablePlace::kind) token and the field of the place, if it has one, under its
/// name: `position` or `key`.
impl ToDiagnosticValue for UnwritablePlace {
    fn to_diagnostic_value(&self) -> DiagnosticValue {
        let mut fields = vec![(String::from("kind"), self.kind().to_diagnostic_value())];
        match self {
            UnwritablePlace::Shown | UnwritablePlace::CommaList => {}
            UnwritablePlace::Item { position } => {
                fields.push((String::from("position"), position.to_diagnostic_value()));
            }
            UnwritablePlace::Key { key } => {
                fields.push((String::from("key"), key.to_diagnostic_value()));
            }
        }
        DiagnosticValue::Map(fields)
    }
}

/// The error that is reported when a placeholder stands where its value is written,
/// and this value is a list or a map without a written form
/// (`flm.userdefs.unwritable-value`).
///
/// The code that gives a placeholder its value decides whether a list or a map has a
/// written form ([`PlaceholderBindings::written_form`](super::PlaceholderBindings::written_form)).
/// The value of a comma-separated argument, the value of a key-value argument, and a list or
/// a map that a [placeholder function](super::function) returned have none.
/// A placeholder in the test argument of a conditional is tested, and the list of a loop
/// `\Foreach` is read item by item. Neither is written, so neither causes this error.
///
/// A placeholder that stands alone as an entry of an argument that is a list gives the entries of
/// its list or map there (see [entries of a list](mod@super::instantiate#entries-of-a-list)).
/// This error is then reported for a map in a comma-separated argument, and for a list or a map
/// inside the value that no entry can hold.
///
/// The [instantiation](fn@super::instantiate) of the template reports this error at
/// the use, and writes nothing in place of the list or the map. The rest of the template
/// is written.
#[derive(Debug, Clone, PartialEq, Eq, DiagnosticInfo)]
#[diagnostic(id = "flm.userdefs.unwritable-value")]
pub struct UnwritableValue {
    /// The definition whose template contains the placeholder, as an author
    /// writes it (`\foo`).
    pub name: String,
    /// The placeholder, with its `#` (`#{author.0}`, `#[f]{keywords}`).
    pub placeholder: String,
    /// What the value is: `list` or `map`.
    pub kind: String,
    /// The place that the value may not take.
    pub place: UnwritablePlace,
}

impl fmt::Display for UnwritableValue {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let UnwritableValue { name, placeholder, kind, place } = self;
        match place {
            UnwritablePlace::Shown => write!(
                f,
                "Unsupported {kind} for placeholder ‘{placeholder}’ in ‘{name}’ (a placeholder shows \
                 content, a text, a number or a truth value)"
            ),
            UnwritablePlace::CommaList => write!(
                f,
                "Unsupported {kind} for placeholder ‘{placeholder}’ in ‘{name}’ (a comma-separated \
                 argument accepts a list)"
            ),
            UnwritablePlace::Item { position } => write!(
                f,
                "Unsupported {kind} at position ‘{position}’ of placeholder ‘{placeholder}’ in ‘{name}’ \
                 (a list entry accepts content, a text, a number or a truth value)"
            ),
            UnwritablePlace::Key { key } => write!(
                f,
                "Unsupported {kind} for key ‘{key}’ of placeholder ‘{placeholder}’ in ‘{name}’ (the \
                 argument declares no {kind} for this key)"
            ),
        }
    }
}

/// The error that is reported when a placeholder stands in a formula, its value is a text or
/// a truth value, and the language has no command that holds a text in a formula
/// (`flm.userdefs.text-in-formula`).
///
/// One declaration of a registry can state that its command holds such a text
/// ([`ElementDef::holds_template_text`](crate::lang::mint::ElementDef::holds_template_text)).
/// The [`math`](crate::stdlib::features::math) feature states it for `\text`, so this error
/// occurs only in a language without that feature.
///
/// The [instantiation](fn@super::instantiate) of the template reports this error at the use,
/// and writes nothing in place of the placeholder. The rest of the template is written.
#[derive(Debug, Clone, PartialEq, Eq, DiagnosticInfo)]
#[diagnostic(
    id = "flm.userdefs.text-in-formula",
    message = "Unsupported {kind} for placeholder ‘{placeholder}’ inside a formula of ‘{name}’ (no \
               feature declares a command for such text)"
)]
pub struct TextInFormula {
    /// The definition whose template contains the placeholder, as an author
    /// writes it (`\foo`).
    pub name: String,
    /// The placeholder, with its `#` (`#{title}`, `#[f]{keywords}`).
    pub placeholder: String,
    /// What the value is: `text` or `truth value`.
    pub kind: String,
}

/// The error that is reported when a conditional `\IfBooleanT`, `\IfBooleanF` or
/// `\IfBooleanTF` tests a value that is not a truth value (`flm.userdefs.bad-truth-value`).
///
/// Content or a text is a truth value when it is the word `true` or `false`, or when it is
/// blank ([`ConditionalTest::Boolean`](super::template::ConditionalTest::Boolean)).
///
/// The [instantiation](fn@super::instantiate) of the template reports this error at the use,
/// once for each test that it evaluates, and the test does not hold. The rest of the template
/// is written.
#[derive(Debug, Clone, PartialEq, Eq, DiagnosticInfo)]
#[diagnostic(
    id = "flm.userdefs.bad-truth-value",
    message = "Invalid truth value ‘{value}’ for ‘{conditional}’ in ‘{name}’: the value must be \
               ‘true’ or ‘false’"
)]
pub struct BadTruthValue {
    /// The definition whose template contains the conditional, as an author
    /// writes it (`\foo`).
    pub name: String,
    /// The conditional, with its backslash (`\IfBooleanTF`).
    pub conditional: String,
    /// The value as the author wrote it, on one line and without comments (`maybe`,
    /// `\emph{true}`). A value that holds only whitespace is one space.
    pub value: String,
}

/// The error that is reported when a [placeholder function](super::function) returns an
/// error (`flm.userdefs.placeholder-function-failed`).
///
/// The [instantiation](fn@super::instantiate) of the template reports this error at the use,
/// and the placeholder has no value there: nothing is written in its place, a conditional tests
/// it as an absent value, and a loop over it has no item. The rest of the template is written.
/// Most templates of features fail as a whole, with an error of another identifier that contains
/// this message (see [failure](super::function#failure)).
#[derive(Debug, Clone, PartialEq, Eq, DiagnosticInfo)]
#[diagnostic(
    id = "flm.userdefs.placeholder-function-failed",
    message = "Function ‘{function}’ failed in placeholder ‘{placeholder}’ in ‘{name}’: {detail}"
)]
pub struct PlaceholderFunctionFailed {
    /// The definition whose template contains the placeholder, as an author
    /// writes it (`\foo`).
    pub name: String,
    /// The placeholder, with its `#` (`#[f]{a, b}`).
    pub placeholder: String,
    /// The name of the function.
    pub function: String,
    /// The text of the error that the function returned.
    pub detail: String,
}

/// The error that is reported when the expand pass fails and returns no tree
/// (`flm.userdefs.expansion-failed`).
///
/// A document cannot cause this error. It is caused by a failing expansion hook
/// (an [`Expand`](super::Expand) implementation that returns
/// [`ExpandError::Hook`](super::ExpandError::Hook)), or by an internal error
/// while the expand pass builds the expanded tree. [`expand`](super::expand)
/// returns this error at the root of the tree, as the diagnostic of
/// [`ExpandFailure::Failed`](super::ExpandFailure::Failed).
#[derive(Debug, Clone, PartialEq, Eq, DiagnosticInfo)]
#[diagnostic(
    id = "flm.userdefs.expansion-failed",
    message = "{detail}"
)]
pub struct ExpansionFailed {
    /// The message of the diagnostic: the [`Display`](fmt::Display) text of the
    /// [`ExpandError`](super::ExpandError) that ended the expand pass.
    pub detail: String,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_placeholder_problem_projects_as_a_token_with_its_payload() {
        let problem = PlaceholderProblem::OutOfRange { arity: 2 };
        assert_eq!(
            problem.to_diagnostic_value(),
            DiagnosticValue::Map(vec![
                (String::from("kind"), DiagnosticValue::Str(String::from("out-of-range"))),
                (String::from("arity"), DiagnosticValue::Int(2)),
            ])
        );
    }

    #[test]
    fn a_definition_problem_projects_as_a_token_with_its_payload() {
        let problem = DefinitionProblem::UnknownDefault { key: String::from("zz") };
        assert_eq!(
            problem.to_diagnostic_value(),
            DiagnosticValue::Map(vec![
                (String::from("kind"), DiagnosticValue::Str(String::from("unknown-default"))),
                (String::from("key"), DiagnosticValue::Str(String::from("zz"))),
            ])
        );
    }
}
