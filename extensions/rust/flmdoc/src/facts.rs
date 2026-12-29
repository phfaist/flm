//! Reading the key–values of a construct: the facts of an item, an entry, a parameter or an
//! item of an inline list, and the options of `docentries`.
//!
//! Each construct that takes key–values names the keys it reads ([`Key`]), what each accepts
//! ([`Accepts`]), and how the keys depend on one another ([`Companion`], [`Required`],
//! [`Exclusive`]). [`argument`] declares the construct's bracket with these keys, so that the
//! parser reads it as a list of entries and FLM reports every other key. [`read`] reads that
//! list and reports, as an Error at the construct, every value a key does not accept, and
//! every key given without what it depends on; the facts it returns hold the keys it read. A
//! key given twice is read once, its last value in effect, as in LaTeX.

use flm_ext::ExtError;
use flm_ext::guest::lang::mint::{ArgDef, ArgStdKind, KeyValsKey, key_vals_argument};
use flm_ext::guest::lang::text::chars_text;
use flm_ext::guest::techy::error::Diagnostic;
use flm_ext::guest::techy::extract::{KeyValsArgument, ParsedKeyValValue};
use flm_ext::guest::techy::node::{Node, Nodes};
use flm_ext::guest::core::lowering::Lowerer;
use flm_ext::guest::stdlib::backends::lowering::is_blank;
use serde_json::json;

/// The Error reported for a value that a key does not accept, a key given without the value
/// it needs, and a flag given a value.
pub(crate) const BAD_VALUE: &str = "flmdoc.key-value";
/// The Error reported for a key given without a key it depends on, a key missing that
/// another key's value needs, and two keys that may not be given together.
pub(crate) const KEY_DEPENDENCY: &str = "flmdoc.key-dependency";

/// What the value of a key may be.
#[derive(Debug, Clone, Copy)]
pub(crate) enum Accepts {
    /// No value: the key alone is the fact (`optional`, `repeatable`).
    Nothing,
    /// Document content: a link, code, an inline list, text.
    Content,
    /// One word, without whitespace: one of the words listed, or any word when the list is
    /// empty.
    Word(&'static [&'static str]),
    /// A whole number, at most the number given, when one is.
    Number(Option<u32>),
}

/// A key a construct reads.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Key {
    /// The key, as written.
    pub(crate) name: &'static str,
    /// What its value may be.
    pub(crate) accepts: Accepts,
    /// The documentation text of its declaration, FLM.
    pub(crate) docs: &'static str,
}

/// The key `name`, whose value is as `accepts` says, documented by `docs`.
pub(crate) const fn key(name: &'static str, accepts: Accepts, docs: &'static str) -> Key {
    Key { name, accepts, docs }
}

/// A key read only together with another: `key` is given with `with`, which has one of the
/// values `values` (any value, or none, when the list is empty).
#[derive(Debug, Clone, Copy)]
pub(crate) struct Companion {
    /// The key that depends on the other.
    pub(crate) key: &'static str,
    /// The key it is read with.
    pub(crate) with: &'static str,
    /// The values of `with` it is read with; any when empty.
    pub(crate) values: &'static [&'static str],
}

/// Keys a value needs: when `key` has the value `value`, each of `needs` is given.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Required {
    /// The key whose value needs the others.
    pub(crate) key: &'static str,
    /// Its value that needs them.
    pub(crate) value: &'static str,
    /// The keys it needs.
    pub(crate) needs: &'static [&'static str],
}

/// Two keys that may not be given together; the first is read, the second is not.
pub(crate) type Exclusive = (&'static str, &'static str);

/// The keys a construct reads and how they depend on one another.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Vocabulary {
    /// The construct, as an author writes it: `docitem`, `\docparam`, …
    pub(crate) construct: &'static str,
    /// The keys it reads.
    pub(crate) keys: &'static [Key],
    /// The keys read only with another.
    pub(crate) companions: &'static [Companion],
    /// The keys a value needs.
    pub(crate) required: &'static [Required],
    /// The keys that may not be given together.
    pub(crate) exclusive: &'static [Exclusive],
}

/// The value read for a key.
#[derive(Debug, Clone)]
pub(crate) enum Given {
    /// The key alone.
    Flag,
    /// Document content, as nodes of the document.
    Content(Nodes),
    /// A word, or a whole number written as one.
    Word(String),
}

/// The facts a construct's bracket gives: each key it read, with its value.
#[derive(Debug, Clone, Default)]
pub(crate) struct Facts {
    given: Vec<(&'static str, Given)>,
}

impl Facts {
    /// Whether the key `key` was read.
    pub(crate) fn has(&self, key: &str) -> bool {
        self.given.iter().any(|(name, _)| *name == key)
    }

    /// The content of the key `key`, when it was read.
    pub(crate) fn content(&self, key: &str) -> Option<&Nodes> {
        self.given.iter().find(|(name, _)| *name == key).and_then(|(_, given)| match given {
            Given::Content(content) => Some(content),
            _ => None,
        })
    }

    /// The word of the key `key`, when it was read.
    pub(crate) fn word(&self, key: &str) -> Option<&str> {
        self.given.iter().find(|(name, _)| *name == key).and_then(|(_, given)| match given {
            Given::Word(word) => Some(word.as_str()),
            _ => None,
        })
    }

    /// Forgets the key `key`.
    fn remove(&mut self, key: &str) {
        self.given.retain(|(name, _)| *name != key);
    }

    /// Records `given` for `key`, in place of an earlier value.
    fn set(&mut self, key: &'static str, given: Given) {
        self.remove(key);
        self.given.push((key, given));
    }
}

/// The declaration of the argument `name`, the bracket that holds the key–values of the
/// construct `vocabulary` describes: a key–value argument with the construct's keys.
pub(crate) fn argument(name: &str, vocabulary: &Vocabulary) -> ArgDef {
    let keys = vocabulary.keys.iter().map(|key| KeyValsKey::new(key.name).docs(key.docs)).collect();
    ArgDef::named(name, ArgStdKind::KeyVals { plain_form: false, keys, additional_keys: false })
}

/// Reads the bracket `argument` of `node`, the construct `vocabulary` describes, which
/// [`argument`] declares: no facts when the bracket is not given. Every problem is reported
/// as an Error at `node`, and the key concerned is not read.
pub(crate) fn read(node: &Node, argument: &str, vocabulary: &Vocabulary, lw: &mut Lowerer) -> Result<Facts, ExtError> {
    let mut facts = Facts::default();
    let Some(KeyValsArgument::List(list)) = key_vals_argument(node, argument)? else { return Ok(facts) };
    let construct = vocabulary.construct;
    for entry in list.iter()? {
        let name = match entry.key() {
            Ok(name) => name,
            // The key holds a command, and is no key of the construct.
            Err(ExtError::Core { .. }) => continue,
            Err(error) => return Err(error),
        };
        // FLM reports an entry with a key that the construct does not declare.
        let Some(key) = vocabulary.keys.iter().find(|key| key.name == name) else { continue };
        let value = entry.value()?;
        let data = json!({ "construct": construct, "key": name });
        let content = match &value {
            Some(value) => value.content()?.map(|content| trimmed(&content)).transpose()?,
            None => None,
        };
        let given = match (key.accepts, content) {
            (Accepts::Nothing, None) => Given::Flag,
            (Accepts::Nothing, Some(_)) => {
                report(lw, node, BAD_VALUE, format!("Key ‘{name}’ of ‘{construct}’ may not have a value"), data)?;
                continue;
            }
            (_, None) => {
                report(lw, node, BAD_VALUE, format!("Missing value for key ‘{name}’ of ‘{construct}’"), data)?;
                continue;
            }
            (Accepts::Content, Some(content)) if content.is_empty() => {
                report(lw, node, BAD_VALUE, format!("Missing value for key ‘{name}’ of ‘{construct}’"), data)?;
                continue;
            }
            (Accepts::Content, Some(content)) => Given::Content(content),
            (Accepts::Word(words), Some(content)) => match word_of(&content)? {
                Some(word) if word.is_empty() => {
                    report(lw, node, BAD_VALUE, format!("Missing value for key ‘{name}’ of ‘{construct}’"), data)?;
                    continue;
                }
                Some(word) if is_one_word(&word) && (words.is_empty() || words.contains(&word.as_str())) => Given::Word(word),
                word => {
                    let written = match word {
                        Some(word) => word,
                        None => written_value(value.as_ref())?,
                    };
                    let rule = match words.is_empty() {
                        true => String::from(": the value must be one word"),
                        false => format!(" (accepted values: {})", quoted(words.iter().copied())),
                    };
                    report_invalid(lw, node, construct, &name, &written, &rule)?;
                    continue;
                }
            },
            (Accepts::Number(max), Some(content)) => match word_of(&content)? {
                Some(word) if is_number_up_to(&word, max) => Given::Word(word),
                word => {
                    let written = match word {
                        Some(word) => word,
                        None => written_value(value.as_ref())?,
                    };
                    let rule = match max {
                        Some(max) => format!(": the value must be a whole number from 0 to {max}"),
                        None => String::from(": the value must be a whole number"),
                    };
                    report_invalid(lw, node, construct, &name, &written, &rule)?;
                    continue;
                }
            },
        };
        facts.set(key.name, given);
    }
    check_dependencies(&mut facts, node, vocabulary, lw)?;
    Ok(facts)
}

/// Reports, and forgets, the keys given without what they depend on: a key read only with
/// another, a value that needs keys that are missing (that key is forgotten), and the second
/// of two keys that may not be given together.
fn check_dependencies(facts: &mut Facts, node: &Node, vocabulary: &Vocabulary, lw: &mut Lowerer) -> Result<(), ExtError> {
    let construct = vocabulary.construct;
    for (first, second) in vocabulary.exclusive {
        if facts.has(first) && facts.has(second) {
            let message = format!("Keys ‘{first}’ and ‘{second}’ of ‘{construct}’ may not be given together");
            report(lw, node, KEY_DEPENDENCY, message, json!({ "construct": construct, "keys": [first, second] }))?;
            facts.remove(second);
        }
    }
    for companion in vocabulary.companions {
        if !facts.has(companion.key) {
            continue;
        }
        let present = match companion.values {
            [] => facts.has(companion.with),
            values => facts.word(companion.with).is_some_and(|word| values.contains(&word)),
        };
        if !present {
            let with = match companion.values {
                [] => format!("‘{}’", companion.with),
                values => values.iter().map(|value| format!("‘{}={value}’", companion.with)).collect::<Vec<_>>().join(" or "),
            };
            let message = format!("Key ‘{}’ of ‘{construct}’ must be given with {with}", companion.key);
            let data = json!({ "construct": construct, "key": companion.key, "with": companion.with });
            report(lw, node, KEY_DEPENDENCY, message, data)?;
            facts.remove(companion.key);
        }
    }
    for required in vocabulary.required {
        if facts.word(required.key) != Some(required.value) {
            continue;
        }
        let missing: Vec<&str> = required.needs.iter().copied().filter(|need| !facts.has(need)).collect();
        if !missing.is_empty() {
            let keys = quoted(missing.iter().copied());
            let noun = if missing.len() == 1 { "key" } else { "keys" };
            let message = format!("Missing {noun} {keys} of ‘{construct}’ for ‘{}={}’", required.key, required.value);
            report(lw, node, KEY_DEPENDENCY, message, json!({ "construct": construct, "key": required.key, "missing": missing }))?;
            facts.remove(required.key);
        }
    }
    Ok(())
}

/// The nodes of `content`, the content of a value, without the blank nodes at either end.
fn trimmed(content: &Nodes) -> Result<Nodes, ExtError> {
    let mut nodes = content.to_vec()?;
    while let Some(last) = nodes.last() {
        if !is_blank(last)? {
            break;
        }
        nodes.pop();
    }
    let mut first = 0;
    while first < nodes.len() && is_blank(&nodes[first])? {
        first += 1;
    }
    Ok(Nodes::from(nodes.split_off(first)))
}

/// The characters of `content`, trimmed, or `None` when it holds anything else.
fn word_of(content: &Nodes) -> Result<Option<String>, ExtError> {
    Ok(chars_text(content)?.map(|word| word.trim().to_string()))
}

/// Whether `word` is one word: it holds no whitespace.
fn is_one_word(word: &str) -> bool {
    !word.chars().any(char::is_whitespace)
}

/// Whether `word` is a whole number, at most `max` when it is given.
fn is_number_up_to(word: &str, max: Option<u32>) -> bool {
    if word.is_empty() || !word.bytes().all(|byte| byte.is_ascii_digit()) {
        return false;
    }
    match max {
        Some(max) => word.parse::<u32>().is_ok_and(|number| number <= max),
        None => true,
    }
}

/// The source text of `value`, trimmed: what follows the `=`, the braces of a value written
/// between braces included. Empty for a key with no value.
fn written_value(value: Option<&ParsedKeyValValue>) -> Result<String, ExtError> {
    let Some(value) = value else { return Ok(String::new()) };
    let nodes = value.nodes()?.unwrap_or_default().to_vec()?;
    // The nodes of a value begin with the `=`, which whitespace and comments may precede.
    let mut text = String::new();
    let mut after_equals = false;
    for node in nodes {
        if after_equals {
            text.push_str(&node.span_content().unwrap_or_default());
        } else {
            after_equals = node.chars()?.as_deref() == Some("=");
        }
    }
    Ok(text.trim().to_string())
}

/// `names` each between ‘…’, separated by commas.
fn quoted<'a>(names: impl Iterator<Item = &'a str>) -> String {
    names.map(|name| format!("‘{name}’")).collect::<Vec<_>>().join(", ")
}

/// Reports the value `written` of the key `name` of `construct`, which the key does not
/// accept, by the rule `rule` (its text after the message's first part), at `node`.
fn report_invalid(lw: &mut Lowerer, node: &Node, construct: &str, name: &str, written: &str, rule: &str) -> Result<(), ExtError> {
    let message = format!("Invalid value ‘{written}’ for key ‘{name}’ of ‘{construct}’{rule}");
    report(lw, node, BAD_VALUE, message, json!({ "construct": construct, "key": name, "value": written }))
}

/// Reports the Error `id` with `message` and `data` at `node`.
pub(crate) fn report(lw: &mut Lowerer, node: &Node, id: &str, message: String, data: serde_json::Value) -> Result<(), ExtError> {
    lw.diagnose(Diagnostic::error(id, message).with_data(data).at(node))
}
