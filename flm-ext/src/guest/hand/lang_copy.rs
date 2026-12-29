//! The guest's own types of `flm:lang/copy`, which hold nodes: a piece of
//! content as data ([`WrittenPiece`]), and the pieces of a value
//! ([`ValuePiece`], [`SynthesizedPiece`], [`CommandPiece`], [`UnwrittenPiece`],
//! [`ArgumentPieces`], [`FieldPiece`]).

use serde_json::{json, Value};

use super::{get, not_shape, object, single};
#[cfg(feature = "native")]
use crate::adapter::handles::CallTable;
#[cfg(feature = "native")]
use crate::adapter::typed::{FromApi, IntoApi};
use crate::adapter::values::JsonForm;
#[cfg(feature = "native")]
use crate::api;
use crate::guest::techy::node::Node;
use crate::runtime::ExtError;

/// Mirrors [`WrittenPiece`](crate::api::lang::copy::WrittenPiece): one piece
/// of content as data: a node of a tree, or characters.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum WrittenPiece {
    /// A node of a tree, shown as the content it is.
    Node(Node),
    /// Characters that are not a node of their own.
    Text(String),
}

/// `{"node": handle}` or `{"text": text}`; the host's
/// `written_piece_to_value`.
impl JsonForm for WrittenPiece {
    fn to_value(&self) -> Value {
        match self {
            WrittenPiece::Node(node) => json!({ "node": node.to_value() }),
            WrittenPiece::Text(text) => json!({ "text": text }),
        }
    }

    fn from_value(value: &Value) -> Result<Self, ExtError> {
        const WHAT: &str = "a written piece";
        match single(value, &["node", "text"]) {
            Some(("node", node)) => Ok(WrittenPiece::Node(JsonForm::from_value(node)?)),
            Some((_, text)) => Ok(WrittenPiece::Text(JsonForm::from_value(text)?)),
            None => Err(not_shape(WHAT, "`{\"node\": node}` or `{\"text\": text}`", value)),
        }
    }
}

/// The api's `WrittenPiece`, its node copied out of the table; the host's
/// `written_piece_from_value`.
#[cfg(feature = "native")]
impl<'c> IntoApi<'c> for &WrittenPiece {
    type Api = api::lang::copy::WrittenPiece<'c>;

    fn into_api(self, table: &mut CallTable<'c>) -> Result<Self::Api, ExtError> {
        use api::lang::copy::WrittenPiece as Api;
        Ok(match self {
            WrittenPiece::Node(node) => Api::Node(node.into_api(table)?),
            WrittenPiece::Text(text) => Api::Text(text.clone()),
        })
    }
}

/// The api's `WrittenPiece`, its node lent; the host's
/// `written_piece_to_value`.
#[cfg(feature = "native")]
impl<'c> FromApi<'c, api::lang::copy::WrittenPiece<'c>> for WrittenPiece {
    fn from_api(api: api::lang::copy::WrittenPiece<'c>, table: &mut CallTable<'c>) -> Result<Self, ExtError> {
        use api::lang::copy::WrittenPiece as Api;
        Ok(match api {
            Api::Node(node) => WrittenPiece::Node(FromApi::from_api(node, table)?),
            Api::Text(text) => WrittenPiece::Text(text),
        })
    }
}

/// Mirrors [`ValuePiece`](crate::api::lang::copy::ValuePiece): one part of
/// the content `copy_pieces_into_value` copies.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ValuePiece {
    /// A node of any tree, copied with its subtree.
    Node(Node),
    /// Characters, added as one new text node.
    Text(String),
    /// A new node of a synthesized element, holding the copy of its own pieces.
    Synthesized(SynthesizedPiece),
    /// A new node of a command of the language, whose arguments hold the
    /// copies of pieces.
    Command(CommandPiece),
    /// A new node of an element that no document writes and whose nodes take
    /// arguments, whose arguments hold the copies of pieces.
    Unwritten(UnwrittenPiece),
}

/// Mirrors [`SynthesizedPiece`](crate::api::lang::copy::SynthesizedPiece): a
/// new node of a synthesized element with one content slot.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SynthesizedPiece {
    /// The name of the node's element.
    pub element: String,
    /// The name of the node's content slot, which holds the copy of `body`.
    pub slot: String,
    /// The node whose span and parsing state the new node takes; `None` for
    /// the anchor's.
    pub at: Option<Node>,
    /// The pieces the node holds, in order.
    pub body: Vec<ValuePiece>,
    /// The node's own data; `None` for a node that carries none.
    pub payload: Option<Value>,
}

/// Mirrors [`CommandPiece`](crate::api::lang::copy::CommandPiece): a new node
/// for a command of the language whose arguments hold value pieces.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CommandPiece {
    /// The command's name without its backslash: `emph`.
    pub name: String,
    /// The node whose span and parsing state the new node takes, and under
    /// whose parsing state the command is looked up; `None` for the anchor's.
    pub at: Option<Node>,
    /// The pieces of each argument, in order; `None` for an argument not
    /// provided.
    pub arguments: Vec<Option<Vec<ValuePiece>>>,
}

/// Mirrors [`UnwrittenPiece`](crate::api::lang::copy::UnwrittenPiece): a new
/// node of an element that no document writes and whose nodes take
/// arguments, named by the feature that declares it, the element's name and
/// the key.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UnwrittenPiece {
    /// The feature that declares the element.
    pub owner: String,
    /// The name of the element.
    pub element: String,
    /// The key of the declaration.
    pub key: String,
    /// The node whose span and parsing state the new node takes; `None` for
    /// the anchor's.
    pub at: Option<Node>,
    /// The content of each argument, in order; `None` for an argument not
    /// provided.
    pub arguments: Vec<Option<ArgumentPieces>>,
}

/// Mirrors [`ArgumentPieces`](crate::api::lang::copy::ArgumentPieces): the
/// content of one argument of an [`UnwrittenPiece`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ArgumentPieces {
    /// The pieces of the argument.
    Content(Vec<ValuePiece>),
    /// The fields of a tack-on argument.
    Fields(Vec<FieldPiece>),
}

/// Mirrors [`FieldPiece`](crate::api::lang::copy::FieldPiece): a field node
/// in a tack-on argument of an [`UnwrittenPiece`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FieldPiece {
    /// The field's name without its backslash: `label`.
    pub name: String,
    /// The pieces of each of the field's arguments, in order; `None` for an
    /// argument not provided.
    pub arguments: Vec<Option<Vec<WrittenPiece>>>,
}

/// `{"owner", "element", "key", "at", "arguments"}`, each argument
/// `{"content": pieces}`, `{"fields": fields}` or `null`; the host's
/// `unwritten_piece_to_value`, read by its `value_piece_from_value` inside
/// `{"unwritten": …}`.
impl JsonForm for UnwrittenPiece {
    fn to_value(&self) -> Value {
        json!({
            "owner": self.owner,
            "element": self.element,
            "key": self.key,
            "at": self.at.to_value(),
            "arguments": self.arguments.to_value(),
        })
    }

    fn from_value(value: &Value) -> Result<Self, ExtError> {
        const WHAT: &str = "an unwritten piece";
        let map = object(WHAT, value)?;
        let arguments: Option<Vec<Option<ArgumentPieces>>> = get(WHAT, map, "arguments")?;
        Ok(UnwrittenPiece {
            owner: get(WHAT, map, "owner")?,
            element: get(WHAT, map, "element")?,
            key: get(WHAT, map, "key")?,
            at: get(WHAT, map, "at")?,
            arguments: arguments.unwrap_or_default(),
        })
    }
}

/// `{"content": pieces}` or `{"fields": fields}`.
impl JsonForm for ArgumentPieces {
    fn to_value(&self) -> Value {
        match self {
            ArgumentPieces::Content(pieces) => json!({ "content": pieces.to_value() }),
            ArgumentPieces::Fields(fields) => json!({ "fields": fields.to_value() }),
        }
    }

    fn from_value(value: &Value) -> Result<Self, ExtError> {
        const WHAT: &str = "the content of an argument of an unwritten piece";
        match single(value, &["content", "fields"]) {
            Some(("content", pieces)) => Ok(ArgumentPieces::Content(JsonForm::from_value(pieces)?)),
            Some((_, fields)) => Ok(ArgumentPieces::Fields(JsonForm::from_value(fields)?)),
            None => Err(ExtError::Value {
                detail: format!("Invalid value ‘{value}’ for {WHAT} (accepted forms: ‘{{\"content\": pieces}}’, ‘{{\"fields\": fields}}’)"),
            }),
        }
    }
}

/// `{"name", "arguments"}`, each argument a list of written pieces or
/// `null`.
impl JsonForm for FieldPiece {
    fn to_value(&self) -> Value {
        json!({ "name": self.name, "arguments": self.arguments.to_value() })
    }

    fn from_value(value: &Value) -> Result<Self, ExtError> {
        const WHAT: &str = "a field piece";
        let map = object(WHAT, value)?;
        let arguments: Option<Vec<Option<Vec<WrittenPiece>>>> = get(WHAT, map, "arguments")?;
        Ok(FieldPiece { name: get(WHAT, map, "name")?, arguments: arguments.unwrap_or_default() })
    }
}

/// `{"node": handle}`, `{"text": text}`, `{"synthesized": {"element",
/// "slot", "at", "body", "payload"}}`, `{"command": {"name", "at",
/// "arguments"}}` or `{"unwritten": …}` ([`UnwrittenPiece`]'s form); read by
/// the host's `value_piece_from_value`.
impl JsonForm for ValuePiece {
    fn to_value(&self) -> Value {
        match self {
            ValuePiece::Node(node) => json!({ "node": node.to_value() }),
            ValuePiece::Text(text) => json!({ "text": text }),
            ValuePiece::Synthesized(piece) => json!({ "synthesized": {
                "element": piece.element,
                "slot": piece.slot,
                "at": piece.at.to_value(),
                "body": piece.body.to_value(),
                "payload": piece.payload,
            } }),
            ValuePiece::Command(piece) => json!({ "command": {
                "name": piece.name,
                "at": piece.at.to_value(),
                "arguments": piece.arguments.to_value(),
            } }),
            ValuePiece::Unwritten(piece) => json!({ "unwritten": piece.to_value() }),
        }
    }

    fn from_value(value: &Value) -> Result<Self, ExtError> {
        const WHAT: &str = "a value piece";
        match single(value, &["node", "text", "synthesized", "command", "unwritten"]) {
            Some(("node", node)) => Ok(ValuePiece::Node(JsonForm::from_value(node)?)),
            Some(("text", text)) => Ok(ValuePiece::Text(JsonForm::from_value(text)?)),
            Some(("unwritten", piece)) => Ok(ValuePiece::Unwritten(JsonForm::from_value(piece)?)),
            Some(("synthesized", piece)) => {
                const WHAT: &str = "a synthesized piece";
                let map = object(WHAT, piece)?;
                let body: Option<Vec<ValuePiece>> = get(WHAT, map, "body")?;
                Ok(ValuePiece::Synthesized(SynthesizedPiece {
                    element: get(WHAT, map, "element")?,
                    slot: get(WHAT, map, "slot")?,
                    at: get(WHAT, map, "at")?,
                    body: body.unwrap_or_default(),
                    payload: map.get("payload").filter(|payload| !payload.is_null()).cloned(),
                }))
            }
            Some((_, piece)) => {
                const WHAT: &str = "a command piece";
                let map = object(WHAT, piece)?;
                let arguments: Option<Vec<Option<Vec<ValuePiece>>>> = get(WHAT, map, "arguments")?;
                Ok(ValuePiece::Command(CommandPiece {
                    name: get(WHAT, map, "name")?,
                    at: get(WHAT, map, "at")?,
                    arguments: arguments.unwrap_or_default(),
                }))
            }
            None => Err(ExtError::Value {
                detail: format!(
                    "Invalid value ‘{value}’ for {WHAT} (accepted forms: ‘{{\"node\": node}}’, ‘{{\"text\": text}}’, ‘{{\"synthesized\": …}}’, ‘{{\"command\": …}}’, ‘{{\"unwritten\": …}}’)"
                ),
            }),
        }
    }
}

/// The api's `ValuePiece`, each node copied out of the table; the host's
/// `value_piece_from_value`.
#[cfg(feature = "native")]
impl<'c> IntoApi<'c> for &ValuePiece {
    type Api = api::lang::copy::ValuePiece<'c>;

    fn into_api(self, table: &mut CallTable<'c>) -> Result<Self::Api, ExtError> {
        use api::lang::copy as api_copy;
        Ok(match self {
            ValuePiece::Node(node) => api_copy::ValuePiece::Node(node.into_api(table)?),
            ValuePiece::Text(text) => api_copy::ValuePiece::Text(text.clone()),
            ValuePiece::Synthesized(piece) => api_copy::ValuePiece::Synthesized(api_copy::SynthesizedPiece {
                element: piece.element.clone(),
                slot: piece.slot.clone(),
                at: piece.at.as_ref().map(|node| node.into_api(table)).transpose()?,
                body: piece.body.as_slice().into_api(table)?,
                payload: piece.payload.clone(),
            }),
            ValuePiece::Command(piece) => api_copy::ValuePiece::Command(api_copy::CommandPiece {
                name: piece.name.clone(),
                at: piece.at.as_ref().map(|node| node.into_api(table)).transpose()?,
                arguments: piece
                    .arguments
                    .iter()
                    .map(|argument| argument.as_ref().map(|pieces| pieces.as_slice().into_api(table)).transpose())
                    .collect::<Result<_, _>>()?,
            }),
            ValuePiece::Unwritten(piece) => api_copy::ValuePiece::Unwritten(piece.into_api(table)?),
        })
    }
}

/// The api's `UnwrittenPiece`, each node copied out of the table; the host's
/// `value_piece_from_value`.
#[cfg(feature = "native")]
impl<'c> IntoApi<'c> for &UnwrittenPiece {
    type Api = api::lang::copy::UnwrittenPiece<'c>;

    fn into_api(self, table: &mut CallTable<'c>) -> Result<Self::Api, ExtError> {
        use api::lang::copy as api_copy;
        let arguments = self
            .arguments
            .iter()
            .map(|argument| {
                argument
                    .as_ref()
                    .map(|argument| {
                        Ok(match argument {
                            ArgumentPieces::Content(pieces) => api_copy::ArgumentPieces::Content(pieces.as_slice().into_api(table)?),
                            ArgumentPieces::Fields(fields) => api_copy::ArgumentPieces::Fields(
                                fields
                                    .iter()
                                    .map(|field| {
                                        let arguments = field
                                            .arguments
                                            .iter()
                                            .map(|argument| {
                                                argument
                                                    .as_ref()
                                                    .map(|pieces| pieces.iter().map(|piece| piece.into_api(table)).collect::<Result<_, _>>())
                                                    .transpose()
                                            })
                                            .collect::<Result<_, ExtError>>()?;
                                        Ok(api_copy::FieldPiece { name: field.name.clone(), arguments })
                                    })
                                    .collect::<Result<_, ExtError>>()?,
                            ),
                        })
                    })
                    .transpose()
            })
            .collect::<Result<_, ExtError>>()?;
        Ok(api_copy::UnwrittenPiece {
            owner: self.owner.clone(),
            element: self.element.clone(),
            key: self.key.clone(),
            at: self.at.as_ref().map(|node| node.into_api(table)).transpose()?,
            arguments,
        })
    }
}

/// The api's `ValuePiece`, each node lent; the host's `value_piece_to_value`.
#[cfg(feature = "native")]
impl<'c> FromApi<'c, api::lang::copy::ValuePiece<'c>> for ValuePiece {
    fn from_api(api: api::lang::copy::ValuePiece<'c>, table: &mut CallTable<'c>) -> Result<Self, ExtError> {
        use api::lang::copy as api_copy;
        let pieces = |pieces: Vec<api_copy::ValuePiece<'c>>, table: &mut CallTable<'c>| {
            pieces.into_iter().map(|piece| ValuePiece::from_api(piece, table)).collect::<Result<Vec<_>, _>>()
        };
        Ok(match api {
            api_copy::ValuePiece::Node(node) => ValuePiece::Node(FromApi::from_api(node, table)?),
            api_copy::ValuePiece::Text(text) => ValuePiece::Text(text),
            api_copy::ValuePiece::Synthesized(piece) => ValuePiece::Synthesized(SynthesizedPiece {
                element: piece.element,
                slot: piece.slot,
                at: piece.at.map(|node| FromApi::from_api(node, table)).transpose()?,
                body: pieces(piece.body, table)?,
                payload: piece.payload,
            }),
            api_copy::ValuePiece::Command(piece) => ValuePiece::Command(CommandPiece {
                name: piece.name,
                at: piece.at.map(|node| FromApi::from_api(node, table)).transpose()?,
                arguments: piece
                    .arguments
                    .into_iter()
                    .map(|argument| argument.map(|argument| pieces(argument, table)).transpose())
                    .collect::<Result<_, _>>()?,
            }),
            api_copy::ValuePiece::Unwritten(piece) => ValuePiece::Unwritten(UnwrittenPiece::from_api(piece, table)?),
        })
    }
}

/// The api's `UnwrittenPiece`, each node lent; the host's
/// `unwritten_piece_to_value`.
#[cfg(feature = "native")]
impl<'c> FromApi<'c, api::lang::copy::UnwrittenPiece<'c>> for UnwrittenPiece {
    fn from_api(api: api::lang::copy::UnwrittenPiece<'c>, table: &mut CallTable<'c>) -> Result<Self, ExtError> {
        use api::lang::copy as api_copy;
        let arguments = api
            .arguments
            .into_iter()
            .map(|argument| {
                argument
                    .map(|argument| {
                        Ok(match argument {
                            api_copy::ArgumentPieces::Content(pieces) => ArgumentPieces::Content(
                                pieces.into_iter().map(|piece| ValuePiece::from_api(piece, table)).collect::<Result<_, ExtError>>()?,
                            ),
                            api_copy::ArgumentPieces::Fields(fields) => ArgumentPieces::Fields(
                                fields
                                    .into_iter()
                                    .map(|field| {
                                        let arguments = field
                                            .arguments
                                            .into_iter()
                                            .map(|argument| {
                                                argument
                                                    .map(|pieces| {
                                                        pieces.into_iter().map(|piece| WrittenPiece::from_api(piece, table)).collect::<Result<_, _>>()
                                                    })
                                                    .transpose()
                                            })
                                            .collect::<Result<_, ExtError>>()?;
                                        Ok(FieldPiece { name: field.name, arguments })
                                    })
                                    .collect::<Result<_, ExtError>>()?,
                            ),
                        })
                    })
                    .transpose()
            })
            .collect::<Result<_, ExtError>>()?;
        Ok(UnwrittenPiece {
            owner: api.owner,
            element: api.element,
            key: api.key,
            at: api.at.map(|node| FromApi::from_api(node, table)).transpose()?,
            arguments,
        })
    }
}

/// The api's `ValuePiece` of an owned piece, as the conversion of a borrowed
/// one.
#[cfg(feature = "native")]
impl<'c> IntoApi<'c> for ValuePiece {
    type Api = api::lang::copy::ValuePiece<'c>;

    fn into_api(self, table: &mut CallTable<'c>) -> Result<Self::Api, ExtError> {
        (&self).into_api(table)
    }
}

/// A list of value pieces, each as [`ValuePiece`]'s conversion.
#[cfg(feature = "native")]
impl<'c> IntoApi<'c> for &[ValuePiece] {
    type Api = Vec<api::lang::copy::ValuePiece<'c>>;

    fn into_api(self, table: &mut CallTable<'c>) -> Result<Self::Api, ExtError> {
        self.iter().map(|piece| piece.into_api(table)).collect()
    }
}
