//! The *placeholder functions* of a language: the functions that a placeholder
//! `#[f]{a, b}` of a template refers to, `f` being the name of the function and `a`
//! and `b` its references.
//!
//! A feature registers a function under a name
//! ([`FeatureBuilder::placeholder_function`](crate::core::registry::FeatureBuilder::placeholder_function)).
//! The [built language](crate::lang::BuiltLang) holds the functions of all features
//! ([`BuiltLang::placeholder_function`](crate::lang::BuiltLang::placeholder_function)),
//! so that every template compiled against this language can use them, whether it
//! belongs to a user definition, to a setting or to a feature.
//!
//! A function receives the values of the references, in the order in which the
//! placeholder writes them, and returns one value. It receives nothing else.
//!
//! The value that it returns is the value of the placeholder. It is written, tested by a
//! conditional, or read by a loop `\Foreach`, as any [value](TemplateValue) is:
//!
//! - A text is written as its characters. It is never parsed: `\emph{x}` is written as these
//!   eight characters. In a formula, a text and a truth value are shown literally, as the
//!   argument of `\text` is.
//! - A list or a map cannot be written. One that stands where a value is written is reported
//!   (`flm.userdefs.unwritable-value`), and nothing is written for it. A loop reads the items of
//!   a list, and an argument that is a list takes the
//!   [entries](mod@super::instantiate#entries-of-a-list) of either: `\section[#[options]{o}]{…}`.
//!
//! The [instantiation](mod@super::instantiate#functions) states when a function is called.
//!
//! # Failure
//!
//! What happens when a function returns an error depends on the template. The message always
//! gives the name of the function and the text of the error.
//!
//! - In a user definition, the error is reported at the use
//!   ([`PlaceholderFunctionFailed`](super::PlaceholderFunctionFailed),
//!   `flm.userdefs.placeholder-function-failed`). In a piece of the metadata, it is reported
//!   under the same identifier. The placeholder has no value, and the rest of the template is
//!   written.
//! - In every other template of a feature (of a number, a label, a heading, the heading of a
//!   theorem or the lead-in of a term), the whole element that the template belongs to is not
//!   written: the equation, the list, the heading, the theorem with its statement, or the term
//!   definition. The error that is reported for it contains this message. Where the template of a
//!   number fails, each reference that shows this number is not written either.
//! - In a fixed text that is written when the registry is built (a closing mark, the word of a
//!   theorem or of a float, the heading above a list of notes), the build of the registry fails,
//!   and its error contains this message.
//!
//! # Content
//!
//! Content reaches a function as a tree ([`TemplateValue::Content`]), whatever holds it: an
//! argument, a default value, the body of an environment, a metadata text marked
//! `markup`, or an item of a loop. A comma-separated argument reaches the function as a
//! [list](TemplateValue::List) of content, and a key-value argument as a
//! [map](TemplateValue::Map) (see [`value_reader`](crate::lang::mint::value_reader)). The
//! placeholders, conditionals and loops of the template in the content are replaced; a use of a
//! user definition in it is not expanded.
//!
//! For a name whose value the owner of the template computes, the function receives the value as
//! the owner gives it. Where the owner gives a node that stands for content, the function receives
//! this node:
//!
//! - A node can point to content of the document, as `#{title}` in the heading of a
//!   [theorem](crate::stdlib::features::theorems::heading) (`TITLE_POINTER`, `RELATION`) and
//!   `#{term}` in the lead-in of a [term definition](crate::stdlib::features::defterm::lead_in)
//!   (`TERM_POINTER`) do. The content stays where the document wrote it and is lowered where the
//!   node is placed. Its nodes are not in the tree that the function receives, so the tree does not
//!   hold the characters of the title or of the term. The function can return the node, also inside
//!   a list or a map. The content is lowered at each place where the node is written. The template
//!   of a theorem heading may write `#{title}` only once, but a function can return its node twice,
//!   in a list or in one content. The HTML, the text output and the rendered LaTeX
//!   (`latex-rendered`) then show the title twice, with the anchors in it. The recomposed LaTeX
//!   (`latex-recomposed`) shows it once, because LaTeX writes the heading there and the template is
//!   not used.
//! - A node can hold content as its body, as `#{name}` in the heading of a theorem
//!   (`NAME_ELEMENT`) does, and the number in the title of a
//!   [heading](crate::stdlib::features::headings::title) (`NUMBER_ELEMENT`), which a function
//!   receives in a list of references (`#[f]{number, number}`; the bracket of `#[f]{number}` holds
//!   keys of the number). The content is the nodes below this node. `chars_text` on the value
//!   returns `None`, because the value holds a node that is not characters; the function reads the
//!   nodes below it.
//!
//! The function reads the nodes of the tree, for example their characters with
//! [`chars_text`](crate::lang::text::chars_text). It can return the content, also inside a list
//! or a map. To return a part of it, a function copies the nodes of this part into a tree of
//! their own with [`copy_run_into_value`](crate::lang::copy::copy_run_into_value). It is called on
//! a [worker thread](crate::lang::guard#the-worker-thread-requirement), as this copy requires.
//!
//! ```
//! use flm_core::lang::copy::{copy_run_into_value, ValueContent};
//! use flm_core::lang::rewrites::userdefs::{PlaceholderFunction, TemplateValue};
//! use flm_core::lang::GuardPolicy;
//!
//! let docs = "The content without its commands.";
//! let plain = PlaceholderFunction::new("demo", "plain", docs, |values| {
//!     let [TemplateValue::Content(content)] = values else {
//!         return Err(String::from("The one value must be content"));
//!     };
//!     let root = content.root();
//!     let kept: Vec<_> = root.children().iter().filter(|node| node.callable_type().is_none()).collect();
//!     copy_run_into_value(&kept, &root, ValueContent::Own, GuardPolicy::StackBudget)
//!         .map(TemplateValue::Content)
//!         .map_err(|error| error.to_string())
//! });
//! assert!(plain.call(&[TemplateValue::Bool(true)]).is_err());
//! ```

use std::fmt;
use std::sync::Arc;

use crate::model::names::{FeatureName, Name};

use super::template::PlaceholderRef;
use super::values::TemplateValue;

/// The code of a placeholder function.
type FunctionCode = dyn Fn(&[TemplateValue]) -> Result<TemplateValue, String> + Send + Sync;

/// A placeholder function: a named function over [template values](TemplateValue),
/// with its documentation and the feature that registers it.
///
/// A copy shares the code of the original.
///
/// # Examples
///
/// ```
/// use flm_core::lang::rewrites::userdefs::{PlaceholderFunction, TemplateValue};
///
/// let first = PlaceholderFunction::new("demo", "first", "The first of its values.", |values| {
///     values.first().cloned().ok_or_else(|| String::from("At least one value must be given"))
/// });
/// let value = first.call(&[TemplateValue::Text(String::from("a")), TemplateValue::Absent]);
/// assert!(matches!(value, Ok(TemplateValue::Text(text)) if text == "a"));
/// assert!(first.call(&[]).is_err());
/// ```
#[derive(Clone)]
pub struct PlaceholderFunction {
    owner: FeatureName,
    name: Name,
    docs: String,
    // One type for a function of the program and for a handler of a script or a
    // WebAssembly guest: a closure that calls the handler.
    code: Arc<FunctionCode>,
}

impl PlaceholderFunction {
    /// Returns the function `name` of the feature `owner`, described by `docs`, whose
    /// code is `function`.
    pub fn new(
        owner: impl Into<FeatureName>,
        name: impl Into<Name>,
        docs: impl Into<String>,
        function: impl Fn(&[TemplateValue]) -> Result<TemplateValue, String> + Send + Sync + 'static,
    ) -> PlaceholderFunction {
        PlaceholderFunction {
            owner: owner.into(),
            name: name.into(),
            docs: crate::kept_docs(docs),
            code: Arc::new(function),
        }
    }

    /// The feature that registers the function.
    pub fn owner(&self) -> &FeatureName {
        &self.owner
    }

    /// The name of the function, which a placeholder writes between its brackets.
    pub fn name(&self) -> &Name {
        &self.name
    }

    /// The documentation of the function: what it returns for which values.
    pub fn docs(&self) -> &str {
        &self.docs
    }

    /// Calls the function with `values`, the values of the references of a placeholder,
    /// in order.
    ///
    /// # Errors
    ///
    /// The text with which the function describes why it returns no value.
    pub fn call(&self, values: &[TemplateValue]) -> Result<TemplateValue, String> {
        (self.code)(values)
    }
}

impl fmt::Debug for PlaceholderFunction {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("PlaceholderFunction")
            .field("owner", &self.owner)
            .field("name", &self.name)
            .field("docs", &self.docs)
            .finish_non_exhaustive()
    }
}

/// A placeholder of a compiled template that applies a function: `#[f]{a, b}`
/// ([`CompiledTemplate::function_call`](super::CompiledTemplate::function_call)).
#[derive(Debug, Clone)]
pub struct FunctionCall {
    /// The placeholder as written, without the `#`: the name of the function in brackets,
    /// then the references in braces, separated by `, ` (`[f]{a, b}`).
    pub written: String,
    /// The function.
    pub function: Arc<PlaceholderFunction>,
    /// The references whose values the function receives, in order.
    pub references: Vec<PlaceholderRef>,
}

/// Whether `name` can be the name of a placeholder function: one or more letters, digits,
/// `_`, `-` and `.`.
pub(crate) fn is_function_name(name: &str) -> bool {
    !name.is_empty() && name.chars().all(|c| c.is_alphabetic() || c.is_ascii_digit() || matches!(c, '_' | '-' | '.'))
}
