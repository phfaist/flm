//! The values that the references of a template stand for, and their shapes.
//!
//! A *reference* is what a placeholder holds between its braces: a name, then a
//! *path* of zero or more *steps*, joined by `.`. In `#{author.0.name}`, the name
//! is `author` and the steps are `0` and `name`.
//!
//! - A [`TemplateValue`] is what a reference stands for in one use of a template:
//!   nothing, FLM content, a truth value, a number, a text, a list or a map.
//! - A [`Shape`] is what is known of the values of a name when the template is
//!   compiled, before any use. The
//!   [vocabulary](super::PlaceholderVocabulary) of a template states one for each
//!   name, and the compiler checks each step of a path against it.
//!
//! The template language does not prescribe how a shape is described. It asks the
//! questions of the trait [`StatedShape`], which the code that gives the name its
//! values answers, for instance from a schema.
//!
//! A step below a list is the position of an item, counted from 0
//! ([`position_of`]), and a step below a map is a key.

use std::any::Any;
use std::fmt;
use std::sync::Arc;

use techy::core::node::NodeTree;

use crate::lang::flm::Flm;

/// What a reference of a template stands for in one use of the template.
///
/// Data converts into a value ([`From`]): `null` is the absent value, a string is
/// a text, and every other value keeps its type.
///
/// ```
/// use flm_core::lang::rewrites::userdefs::TemplateValue;
/// use serde_json::json;
///
/// let TemplateValue::Map(author) = TemplateValue::from(json!({ "name": "Ada", "email": null })) else {
///     panic!("a map converts into a map");
/// };
/// assert!(matches!(&author[0], (key, TemplateValue::Text(text)) if key == "name" && text == "Ada"));
/// assert!(matches!(&author[1], (key, TemplateValue::Absent) if key == "email"));
/// ```
#[derive(Debug, Clone, Default)]
pub enum TemplateValue {
    /// No value: an argument left out that has no default value, a missing key, or
    /// `null` in data.
    #[default]
    Absent,
    /// FLM content: the children of the root of the tree.
    ///
    /// Content that is a part of other content, such as nodes that a [placeholder
    /// function](super::function#content) finds below the content that it receives, is a tree
    /// of its own, which
    /// [`copy_run_into_value`](crate::lang::copy::copy_run_into_value) makes from these nodes.
    /// The copies keep the positions of the nodes in their sources.
    Content(Arc<NodeTree<Flm>>),
    /// A truth value.
    Bool(bool),
    /// A number.
    Number(serde_json::Number),
    /// A text: characters, which are never parsed as markup.
    Text(String),
    /// A list of values. An item can be [`Absent`](TemplateValue::Absent).
    List(Vec<TemplateValue>),
    /// A map: each key once, with its value, in the order of the data.
    Map(Vec<(String, TemplateValue)>),
}

impl TemplateValue {
    /// The value that the step `step` leads to: the item at that position of a list
    /// ([`position_of`]), or the value under that key of a map. A step that the value
    /// does not have leads to [`Absent`](TemplateValue::Absent): a missing key, a
    /// position past the end, and every step below a value that is neither a list
    /// nor a map.
    pub fn step(&self, step: &str) -> &TemplateValue {
        let found = match self {
            TemplateValue::List(items) => position_of(step).and_then(|position| items.get(position)),
            TemplateValue::Map(entries) => entries.iter().find(|(key, _)| key == step).map(|(_, value)| value),
            _ => None,
        };
        found.unwrap_or(&TemplateValue::Absent)
    }

    /// The value that the path `path` leads to, one [`step`](TemplateValue::step)
    /// after the other; the value itself for an empty path.
    ///
    /// ```
    /// use flm_core::lang::rewrites::userdefs::TemplateValue;
    /// use serde_json::json;
    ///
    /// let author = TemplateValue::from(json!([{ "name": "Ada" }]));
    /// assert!(matches!(author.at(&["0", "name"]), TemplateValue::Text(text) if text == "Ada"));
    /// assert!(matches!(author.at(&["1", "name"]), TemplateValue::Absent));
    /// ```
    pub fn at(&self, path: &[impl AsRef<str>]) -> &TemplateValue {
        path.iter().fold(self, |value, step| value.step(step.as_ref()))
    }
}

impl From<serde_json::Value> for TemplateValue {
    fn from(data: serde_json::Value) -> TemplateValue {
        match data {
            serde_json::Value::Null => TemplateValue::Absent,
            serde_json::Value::Bool(value) => TemplateValue::Bool(value),
            serde_json::Value::Number(number) => TemplateValue::Number(number),
            serde_json::Value::String(text) => TemplateValue::Text(text),
            serde_json::Value::Array(items) => {
                TemplateValue::List(items.into_iter().map(TemplateValue::from).collect())
            }
            serde_json::Value::Object(entries) => {
                TemplateValue::Map(entries.into_iter().map(|(key, value)| (key, value.into())).collect())
            }
        }
    }
}

/// The position that the step `step` of a path designates below a list, counted
/// from 0; `None` for a step that is not a position.
///
/// A step is a position when it is a run of decimal digits, with no sign. A number that
/// `usize` cannot hold gives [`usize::MAX`], a position past the end of every list.
///
/// ```
/// use flm_core::lang::rewrites::userdefs::position_of;
///
/// assert_eq!(position_of("12"), Some(12));
/// assert_eq!(position_of("+1"), None);
/// assert_eq!(position_of("first"), None);
/// ```
pub fn position_of(step: &str) -> Option<usize> {
    let is_position = !step.is_empty() && step.bytes().all(|byte| byte.is_ascii_digit());
    is_position.then(|| step.parse().unwrap_or(usize::MAX))
}

/// What is known of the values of a name of a template when the template is
/// compiled.
///
/// Two shapes are equal when they are the same variant and, for
/// [`Stated`](Shape::Stated), the same object ([`Arc::ptr_eq`]).
#[derive(Clone, Default)]
pub enum Shape {
    /// The name holds FLM content, or no value. A path below it is an error.
    #[default]
    Content,
    /// Nothing is known of the values. The compiler checks no step below them.
    Unknown,
    /// The shape that the code behind the name describes, by answering the
    /// questions of [`StatedShape`].
    Stated(Arc<dyn StatedShape>),
}

impl Shape {
    /// The shape that `shape` describes.
    pub fn stated(shape: impl StatedShape) -> Shape {
        Shape::Stated(Arc::new(shape))
    }

    /// The shape of the values that the step `step` leads to, or `None` when no
    /// value of this shape has such a step. A step below an unknown shape leads
    /// to an unknown shape.
    pub fn step(&self, step: &str) -> Option<Shape> {
        match self {
            Shape::Content => None,
            Shape::Unknown => Some(Shape::Unknown),
            Shape::Stated(shape) => shape.step(step),
        }
    }

    /// The shape of the items of the lists of this shape, or `None` when the
    /// shape admits no list. The items of an unknown shape have an unknown
    /// shape.
    pub fn items(&self) -> Option<Shape> {
        match self {
            Shape::Content => None,
            Shape::Unknown => Some(Shape::Unknown),
            Shape::Stated(shape) => shape.items(),
        }
    }
}

impl fmt::Debug for Shape {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Shape::Content => f.write_str("Content"),
            Shape::Unknown => f.write_str("Unknown"),
            Shape::Stated(shape) => f.debug_tuple("Stated").field(shape).finish(),
        }
    }
}

impl PartialEq for Shape {
    fn eq(&self, other: &Shape) -> bool {
        match (self, other) {
            (Shape::Content, Shape::Content) | (Shape::Unknown, Shape::Unknown) => true,
            (Shape::Stated(one), Shape::Stated(another)) => Arc::ptr_eq(one, another),
            _ => false,
        }
    }
}

impl Eq for Shape {}

/// The questions that the template language asks of a shape. The code that gives a
/// name its values answers them ([`Shape::Stated`]).
///
/// One shape can admit values of several kinds, such as one text or a list of
/// texts. Each answer then covers every kind that the shape admits.
///
/// # Examples
///
/// The shape of a list of maps, each of which has the key `name` alone, whose
/// value is content:
///
/// ```
/// use flm_core::lang::rewrites::userdefs::{position_of, PlaceholderVocabulary, Shape, StatedShape};
///
/// #[derive(Debug)]
/// struct Authors;
/// #[derive(Debug)]
/// struct Author;
///
/// impl StatedShape for Authors {
///     fn step(&self, step: &str) -> Option<Shape> {
///         position_of(step).and_then(|_| self.items())
///     }
///     fn items(&self) -> Option<Shape> {
///         Some(Shape::stated(Author))
///     }
/// }
///
/// impl StatedShape for Author {
///     fn step(&self, step: &str) -> Option<Shape> {
///         (step == "name").then_some(Shape::Content)
///     }
///     fn items(&self) -> Option<Shape> {
///         None
///     }
/// }
///
/// let vocabulary =
///     PlaceholderVocabulary::new(0).extra_with_shape("author", false, Shape::stated(Authors));
/// let reference = vocabulary.resolve("author.0.name", 0).unwrap();
/// assert_eq!(reference.path, ["0", "name"]);
/// assert!(vocabulary.resolve("author.0.email", 0).is_err());
/// ```
///
/// Code that receives a shape of its own back can read it as its type: a `&dyn StatedShape`
/// converts to a `&dyn Any`.
pub trait StatedShape: Any + fmt::Debug + Send + Sync {
    /// Returns the shape of the values that the step `step` leads to: an item of
    /// a list, where `step` is a position ([`position_of`]), or the value under
    /// the key `step` of a map. Returns `None` when no value of this shape has
    /// such a step, as for every step below a shape that admits neither a list
    /// nor a map.
    fn step(&self, step: &str) -> Option<Shape>;

    /// Returns the shape of the items of the lists that this shape admits, or
    /// `None` when it admits no list. A loop `\Foreach` over a value of a shape that
    /// admits no list is refused when the template is compiled, so return a shape
    /// wherever a list is not excluded: a loop runs once over a value that is not a list.
    fn items(&self) -> Option<Shape>;
}
