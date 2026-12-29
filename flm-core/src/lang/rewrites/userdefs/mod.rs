//! This module implements *user definitions*: macros, environments and special
//! character sequences that an author or a program defines by substitution. It
//! also provides the *expand pass*, which replaces each use of a user definition
//! in a document tree by the template of the definition.
//!
//! # User definitions and the expand pass
//!
//! A user definition ([`Definition`]) consists of a name, a kind (macro,
//! environment or special character sequence), an argument syntax, a template,
//! and parsing modes ([`DefinitionModes`]: text mode, math mode, or both). The
//! *template* is FLM text with *placeholders*: `#1` or `#{name}` refers to an
//! argument, and `#{body}` refers to the body of an environment. A *use site* is
//! a node of a document tree at which the author of the document uses a
//! definition. For instance, if the macro `\hi` has one argument and the
//! template `Hello, #1!`, the use site `\hi{World}` expands to `Hello, World!`.
//!
//! A program declares user definitions in the configuration of the
//! [`userdefs` feature](crate::stdlib::features::userdefs)
//! ([`UserdefsConfig`](crate::stdlib::features::userdefs::UserdefsConfig)), and
//! then builds the registry from this configuration. The user definitions of a
//! registry cannot change afterwards. With the `flm` program, the author of a
//! document can also declare user definitions in the front matter of the
//! document. An author cannot define a command in the body of a document: FLM
//! has no `\newcommand`.
//!
//! The `userdefs` feature registers each user definition as an element of the
//! [registry](crate::core::registry) that carries the [`Expand`] aspect. (An
//! [aspect](crate::guide::concepts_overview#elements-and-aspects) is a piece of
//! behavior attached to an element.) The feature compiles the templates during
//! the build of the registry, once the language of the registry is complete. It
//! parses each template in the initial parsing state of this language. A
//! template can therefore contain every element that is available at the top
//! level of a document, other user definitions included, and its meaning does
//! not depend on the place of the use site.
//!
//! The expand pass ([`expand`]) replaces every use site in a tree by the template
//! of the definition, *instantiated* with the arguments of the use site: the pass
//! replaces each placeholder by its value, each conditional by the branch that
//! its test selects, and each loop `\Foreach` by a copy of its body for each
//! item. The pass runs in two [rewrite
//! stages](crate::core::stage::RewriteStage) of the `userdefs` feature, one for
//! each [`ExpandPolicy`]. A program can also call [`expand`] on a tree of its
//! own.
//!
//! The guide describes user definitions for the authors of documents: [author
//! definitions](crate::guide::language_syntax#author-definitions), [the template
//! language](crate::guide::language_syntax#the-template-language), and the
//! [conditionals](crate::guide::language_syntax#conditionals), which test the
//! arguments of a use site inside a template. Other features have templates in
//! the same template language, such as the number template of a counter style
//! (see [the template language shared by
//! features](crate::guide::concepts_overview#the-template-language-shared-by-features)).
//! The template language corresponds to the `substmacros` feature of the Python
//! implementation of FLM, and the migration guide lists the differences ([user
//! definitions and the template
//! language](crate::guide::python_flm_migration#user-definitions-and-the-template-language)).
//!
//! # Expansion of a use site
//!
//! - The expand pass inserts the nodes of the instantiated template in place of
//!   the use site, without a wrapper node. For instance, when the
//!   [block-structure pass](super::blocks) runs later, it splits the enclosing
//!   paragraph at a paragraph break of the template.
//! - The pass replaces a placeholder of an argument by the content nodes of the
//!   argument, as the parser read them at the use site. The delimiters of the
//!   argument, such as its braces, are not part of its content. The content nodes
//!   keep their positions in the document, and the pass does not parse them
//!   again. Therefore the template of a definition has no influence on how the
//!   parser reads the arguments.
//! - The value of a comma-separated argument is a list, and that of a key-value
//!   argument a map ([`value_reader`](crate::lang::mint::value_reader)). A template
//!   writes the content of an item or of a key (`#{keys.0}`, `#{o.alt}`). It gives the
//!   whole list or map to an argument that is a list, which takes its entries
//!   (`\ref{#{keys}}`, [entries of a list](mod@instantiate#entries-of-a-list)).
//! - The pass creates a source for each use site. This source contains the text
//!   of the template and stores the position of the use site. The nodes that the
//!   pass copies from the template keep their positions in this text. A program
//!   can therefore trace each expanded node to its position in the template and
//!   to the use site.
//! - The pass then expands the instantiated template, one level deeper, so that
//!   it also expands the use sites in the template and in the arguments. The
//!   instance of a `per-plan` definition is expanded whole, the use sites of
//!   `always` definitions included ([`ExpandSet::within_instance`]).
//!   [`ExpandOptions::recursion_limit`] is the maximum number of nested
//!   expansions. This limit applies to every [`Expand`] implementation,
//!   including those of other crates.
//! - No placeholder node remains in the expanded tree.
//!
//! # Errors in user definitions and at use sites
//!
//! When the registry is built, the template compiler ([`compile`]) reports each
//! problem in a user definition, such as a placeholder that refers to an
//! argument that the definition does not have. The compiler then refuses the
//! definition, and the build of the registry continues.
//!
//! The expand pass reports a problem at a use site, such as a use of a refused
//! definition, as an Error diagnostic. The pass replaces this use site by its
//! literal source text and expands the rest of the tree. A placeholder is alone
//! replaced by nothing, and is reported in the same way, in three cases: its value is a
//! list or a map that its place does not accept; its value is a text or a truth value, it stands
//! in a formula, and the language states no command for such a value; its function
//! returns an error.
//!
//! In some cases, the expand pass fails and returns no expanded tree
//! ([`ExpandFailure`]), for instance for a tree that is nested more deeply than
//! the [recursion guard](crate::lang::guard) allows, or when an expansion hook
//! fails. The [`diagnostics`] module describes each condition.
//!
//! # Contents of this module
//!
//! - [`definition`]: [`Definition`], the declaration of a user definition;
//!   [`UserDefinition`], the data of the element of a definition, which
//!   implements [`Expand`]; and [`compile`], which compiles the templates of a
//!   definition into a [`CompiledDefinition`]. [`compile_with`] does the same
//!   with a [`TemplateLanguage`] that the caller builds once for many
//!   definitions.
//! - [`template`]: the template language and the compiler that turns one
//!   template text into a [`CompiledTemplate`] ([`compile_template`],
//!   [`compile_template_with`]). The compiler checks every placeholder of the
//!   template.
//! - [`foreach`]: the loop `\Foreach` of the template language, and what a compiled
//!   template holds of it ([`Foreach`]).
//! - [`function`]: the functions that a placeholder can apply to its references
//!   ([`PlaceholderFunction`]), and what a compiled template holds of such a placeholder
//!   ([`FunctionCall`]).
//! - [`values`]: what a reference of a template stands for ([`TemplateValue`]),
//!   and what is known of it when the template is compiled ([`Shape`]).
//! - [`hook`]: the [`Expand`] aspect; the [`Expander`] interface, through which
//!   an `Expand` implementation instantiates a template or reports a problem at
//!   a use site; and [`PlaceholderBindings`], which returns the value of each
//!   placeholder at one use site.
//! - [`instantiate`](mod@instantiate): the function
//!   [`instantiate`](fn@instantiate), which instantiates a compiled template. To
//!   fill a template of your own feature with values that the feature computed,
//!   call this function with [`ValueBindings`]. With [`ExtraValues`], an
//!   expansion hook adds the values that it computed to the placeholder bindings
//!   of a use site.
//! - [`pass`]: the expand pass [`expand`], its options ([`ExpandOptions`]) and
//!   its failure ([`ExpandFailure`]).
//! - [`diagnostics`]: the conditions that the template compiler and the expand
//!   pass report.

mod argument_default;
pub mod definition;
pub mod diagnostics;
pub mod foreach;
pub mod function;
pub mod hook;
pub mod instantiate;
pub mod pass;
pub mod template;
pub mod values;

pub use definition::{
    compile, compile_with, ArgumentValue, ArgumentValues, CompiledDefinition, Definition, DefinitionBindings, DefinitionKind,
    DefinitionModes,
    EffectiveSignature, ModeVariant, NotRecomposable, RegistryBuildFacts, UserDefinition,
};

pub use diagnostics::{
    BadDefinition, BadForeach, BadPlaceholder, BadTruthValue, DefinitionProblem, ExpansionFailed, ForeachProblem,
    PlaceholderFunctionFailed, PlaceholderProblem, RecursionLimit, TextInFormula,
    UnwritablePlace, UnwritableValue,
};
pub use foreach::Foreach;
pub use function::{FunctionCall, PlaceholderFunction};
pub use hook::{
    Expand, ExpandCx, ExpandError, ExpandPolicy, ExpandSet, Expander, Expansion,
    PlaceholderBindings, PlaceholderValue,
};
pub use instantiate::{instantiate, ExtraValues, LayeredBindings, ValueBindings};
pub(crate) use pass::expand_kept;
pub use pass::{expand, ExpandFailure, ExpandOptions, DEFAULT_RECURSION_LIMIT};
pub use template::{
    compile_in_modes, compile_template, compile_template_with, CompiledTemplate, PlaceholderRef,
    PlaceholderTarget, PlaceholderVocabulary, ResolvedReference, TemplateLanguage, TemplateSpec,
};
pub use values::{position_of, Shape, StatedShape, TemplateValue};
