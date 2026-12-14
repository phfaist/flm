//! This module defines the conditions that the template compiler reports when it
//! compiles the templates of a user definition, and that the [expand
//! pass](super::expand) reports when it expands the use sites of user
//! definitions. (A [condition](crate::guide::concepts_overview#diagnostics) is
//! the typed body of a diagnostic.)
//!
//! - [`BadPlaceholder`] (`flm.userdefs.bad-placeholder`): a placeholder of a
//!   template is invalid, or it has no value at a use site.
//! - [`BadDefinition`] (`flm.userdefs.bad-definition`): a user definition is
//!   invalid, or the expand pass cannot expand a use site of a definition.
//! - [`RecursionLimit`] (`flm.userdefs.recursion-limit`): an expansion would
//!   exceed the limit on nested expansions.
//! - [`ExpansionFailed`] (`flm.userdefs.expansion-failed`): the expand pass
//!   fails and returns no tree.
//!
//! When the template compiler ([`compile`](super::compile)) finds a problem in
//! the templates of a definition, it refuses the definition and returns the
//! diagnostics as its error. The expand pass then reports each use site of this
//! definition with `flm.userdefs.bad-definition`. When the expand pass finds a
//! problem at a use site, it replaces the use site by its literal source text
//! and expands the rest of the tree.
//!
//! [`BadPlaceholder`] and [`BadDefinition`] contain a *problem* value
//! ([`PlaceholderProblem`], [`DefinitionProblem`]), which describes what is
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
    /// A named placeholder, such as `#{title}`, whose name is neither the name of
    /// an argument nor a placeholder name that an expansion hook of the
    /// definition computes
    /// ([`Definition::extra_placeholders`](super::Definition::extra_placeholders)).
    UnknownName,
    /// A `#{body}` placeholder in a template whose definition has no body. Only an
    /// environment has a body.
    NoBody,
    /// A substitution argument (the bracketed part of `#[…]{name}`) on a
    /// placeholder that does not accept one. Only a placeholder name that an
    /// expansion hook computes accepts a substitution argument, and only if you
    /// declare the name with `substitution` set to `true`
    /// ([`Definition::extra_placeholder`](super::Definition::extra_placeholder)).
    SubstitutionNotAccepted,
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
            PlaceholderProblem::NoBody => "no-body",
            PlaceholderProblem::SubstitutionNotAccepted => "substitution-not-accepted",
            PlaceholderProblem::Unresolvable => "unresolvable",
            PlaceholderProblem::DefaultCycle => "default-cycle",
        }
    }
}

/// In diagnostic data, a problem is a map that contains the
/// [`kind`](PlaceholderProblem::kind) token and, for
/// [`OutOfRange`](PlaceholderProblem::OutOfRange), the field `arity`.
impl ToDiagnosticValue for PlaceholderProblem {
    fn to_diagnostic_value(&self) -> DiagnosticValue {
        let mut fields = vec![(String::from("kind"), self.kind().to_diagnostic_value())];
        if let PlaceholderProblem::OutOfRange { arity } = self {
            fields.push((String::from("arity"), arity.to_diagnostic_value()));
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
    /// and any substitution argument (`1`, `body`, `title`).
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
            PlaceholderProblem::NoBody => write!(
                f,
                "Invalid placeholder ‘#{reference}’; ‘{name}’ has no body"
            ),
            PlaceholderProblem::SubstitutionNotAccepted => write!(
                f,
                "Placeholder ‘#{reference}’ in definition of ‘{name}’ does not accept any \
                 bracketed modifiers (‘[…]’)"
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
    /// [`TemplateLanguage::new`](super::TemplateLanguage::new) failed to build
    /// the template language: [minting](crate::lang::mint) the declarations of
    /// the conditionals failed.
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
            DefinitionProblem::Minting { .. } => "minting",
            DefinitionProblem::ParseFailed { .. } => "parse-failed",
            DefinitionProblem::TackOnPlaceholder { .. } => "tack-on-placeholder",
        }
    }
}

/// In diagnostic data, a problem is a map that contains the
/// [`kind`](DefinitionProblem::kind) token and the field of the problem, if it
/// has one, under the name of the field: `mode`, `key`, `detail` or
/// `reference`. The data contains the parsing mode `mode` as `text` or `math`.
impl ToDiagnosticValue for DefinitionProblem {
    fn to_diagnostic_value(&self) -> DiagnosticValue {
        let mut fields = vec![(String::from("kind"), self.kind().to_diagnostic_value())];
        match self {
            DefinitionProblem::UnknownDefault { key } => {
                fields.push((String::from("key"), key.to_diagnostic_value()));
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
