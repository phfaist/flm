//! The value types of the render options of the `latex-recomposed` backend
//! ([`LatexRecomposedRenderOptions`](super::LatexRecomposedRenderOptions)):
//! **LaTeX text** ([`LatexText`]), a float's **placement**
//! ([`FloatPlacement`]) and the **environment of a code block** written
//! without its LaTeX hook ([`CodeBlockNohookEnvironment`]).
//!
//! Each type refuses an invalid value when the options are read, with an error
//! that names the setting's key, so that a lowering rule that reads an option
//! of one of these types writes its value as it is and checks nothing.

use std::borrow::Cow;
use std::fmt;

use crate::stdlib::backends::latex::{LatexRawPayload, comment_percent};

/// The pattern of the settings schema for [`LatexText`]: every `\` takes the
/// character after it, so a `%` is matched only where a `\` escapes it.
const LATEX_TEXT_PATTERN: &str = r"^(?:[^\\%]|\\[\s\S])*\\?$";

/// The pattern of the settings schema for [`FloatPlacement`].
const FLOAT_PLACEMENT_PATTERN: &str = "^[htbpH!]*$";

/// LaTeX text given in a render option, such as the
/// [`float_preamble`](super::LatexRecomposedRenderOptions::float_preamble): a
/// string that holds no `%` starting a LaTeX comment ([`comment_percent`]).
/// An escaped `\%` is a percent sign and is accepted.
///
/// A lowering rule stages the text as a raw construct node
/// ([`raw_payload`](Self::raw_payload)), and the recomposed LaTeX holds it as
/// given. Nothing else about it is checked: that it is valid LaTeX where it is
/// written is the user's to ensure, and the documentation of each option of
/// this type says so.
///
/// The settings read it from a string; a string with a comment is refused
/// ([`InvalidLatexText`]).
///
/// # Examples
///
/// ```
/// use flm_core::stdlib::backends::latex_recomposed::LatexText;
///
/// let text = LatexText::new("\\centering").unwrap();
/// assert_eq!(text.as_str(), "\\centering");
/// assert!(LatexText::new("100\\% sure").is_ok());
/// assert!(LatexText::new("\\centering % a comment").is_err());
/// ```
#[derive(Debug, Clone, PartialEq, Eq, Hash, Default, serde::Serialize, serde::Deserialize)]
#[serde(try_from = "String")]
pub struct LatexText(String);

impl LatexText {
    /// The LaTeX text `text`, or the error [`InvalidLatexText`] where it holds
    /// a `%` that starts a comment.
    pub fn new(text: impl Into<String>) -> Result<LatexText, InvalidLatexText> {
        let text = text.into();
        match comment_percent(&text) {
            Some(at) => Err(InvalidLatexText { text, at }),
            None => Ok(LatexText(text)),
        }
    }

    /// The text as given.
    pub fn as_str(&self) -> &str {
        &self.0
    }

    /// Whether the text is empty.
    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    /// The payload of the raw construct node that writes the text as given.
    pub fn raw_payload(&self) -> LatexRawPayload {
        LatexRawPayload::new(self.0.as_str())
    }
}

impl TryFrom<String> for LatexText {
    type Error = InvalidLatexText;

    fn try_from(text: String) -> Result<LatexText, InvalidLatexText> {
        LatexText::new(text)
    }
}

impl schemars::JsonSchema for LatexText {
    fn inline_schema() -> bool {
        true
    }

    fn schema_name() -> Cow<'static, str> {
        Cow::Borrowed("LatexText")
    }

    fn json_schema(_generator: &mut schemars::SchemaGenerator) -> schemars::Schema {
        schemars::json_schema!({ "type": "string", "pattern": LATEX_TEXT_PATTERN })
    }
}

/// The error of [`LatexText::new`]: the text holds a `%` that starts a LaTeX
/// comment.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InvalidLatexText {
    /// The text refused.
    pub text: String,
    /// The byte offset of the `%` that starts the comment.
    pub at: usize,
}

impl fmt::Display for InvalidLatexText {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "LaTeX text may not hold a ‘%’ starting a comment, as ‘{}’ does; use ‘\\%’ for a percent sign",
            self.text
        )
    }
}

impl std::error::Error for InvalidLatexText {}

/// The default placement of a float, `tbph`
/// ([`FloatPlacement::default`]).
pub const DEFAULT_FLOAT_PLACEMENT: &str = "tbph";

/// The placement of a LaTeX float, the optional argument of
/// `\begin{figure}`: a possibly empty sequence of the letters `h`, `t`, `b`,
/// `p`, `H` and `!`, written as given. The default is
/// [`DEFAULT_FLOAT_PLACEMENT`], `tbph`.
///
/// The settings read it from a string; a string with any other character is
/// refused ([`InvalidFloatPlacement`]). Which letters LaTeX accepts together,
/// and the package that `H` needs (`float`), are LaTeX's matter and are not
/// checked.
///
/// # Examples
///
/// ```
/// use flm_core::stdlib::backends::latex_recomposed::FloatPlacement;
///
/// assert_eq!(FloatPlacement::default().as_str(), "tbph");
/// assert!(FloatPlacement::new("!ht").is_ok());
/// assert!(FloatPlacement::new("").unwrap().is_empty());
/// assert!(FloatPlacement::new("[t]").is_err());
/// ```
#[derive(Debug, Clone, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
#[serde(try_from = "String")]
pub struct FloatPlacement(String);

impl FloatPlacement {
    /// The letters a placement may hold.
    pub const LETTERS: [char; 6] = ['h', 't', 'b', 'p', 'H', '!'];

    /// The placement `letters`, or the error [`InvalidFloatPlacement`] where
    /// it holds a character other than [`LETTERS`](Self::LETTERS).
    pub fn new(letters: impl Into<String>) -> Result<FloatPlacement, InvalidFloatPlacement> {
        let letters = letters.into();
        if letters.chars().all(|ch| FloatPlacement::LETTERS.contains(&ch)) {
            Ok(FloatPlacement(letters))
        } else {
            Err(InvalidFloatPlacement { letters })
        }
    }

    /// The letters as given.
    pub fn as_str(&self) -> &str {
        &self.0
    }

    /// Whether the placement is empty, so that no optional argument is
    /// written.
    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }
}

impl Default for FloatPlacement {
    fn default() -> FloatPlacement {
        FloatPlacement(String::from(DEFAULT_FLOAT_PLACEMENT))
    }
}

impl TryFrom<String> for FloatPlacement {
    type Error = InvalidFloatPlacement;

    fn try_from(letters: String) -> Result<FloatPlacement, InvalidFloatPlacement> {
        FloatPlacement::new(letters)
    }
}

impl schemars::JsonSchema for FloatPlacement {
    fn inline_schema() -> bool {
        true
    }

    fn schema_name() -> Cow<'static, str> {
        Cow::Borrowed("FloatPlacement")
    }

    fn json_schema(_generator: &mut schemars::SchemaGenerator) -> schemars::Schema {
        schemars::json_schema!({ "type": "string", "pattern": FLOAT_PLACEMENT_PATTERN })
    }
}

/// The error of [`FloatPlacement::new`]: the placement holds a character
/// other than `h`, `t`, `b`, `p`, `H` and `!`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InvalidFloatPlacement {
    /// The placement refused.
    pub letters: String,
}

impl fmt::Display for InvalidFloatPlacement {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "a float placement may only hold the letters ‘h’, ‘t’, ‘b’, ‘p’, ‘H’ and ‘!’, not ‘{}’",
            self.letters
        )
    }
}

impl std::error::Error for InvalidFloatPlacement {}

/// The LaTeX environment in which a code block is written without its LaTeX
/// hook: the value of the render option
/// [`code_block_nohook_environment`](super::LatexRecomposedRenderOptions::code_block_nohook_environment),
/// read by the settings from `verbatim` or `lstlisting`. Any other string is
/// refused when the options are read.
///
/// # Examples
///
/// ```
/// use flm_core::stdlib::backends::latex_recomposed::CodeBlockNohookEnvironment;
///
/// assert_eq!(CodeBlockNohookEnvironment::default(), CodeBlockNohookEnvironment::Verbatim);
/// assert_eq!(CodeBlockNohookEnvironment::Lstlisting.as_str(), "lstlisting");
/// ```
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, serde::Serialize, serde::Deserialize)]
#[derive(schemars::JsonSchema)]
#[serde(rename_all = "lowercase")]
pub enum CodeBlockNohookEnvironment {
    /// LaTeX's own environment, `\begin{verbatim}` … `\end{verbatim}`: the
    /// block's language is not written, and no package is requested. The
    /// default.
    #[default]
    Verbatim,
    /// The environment of the `listings` package,
    /// `\begin{lstlisting}[language=<lang>]` … `\end{lstlisting}`, the
    /// brackets empty where the block has no language; the package is
    /// requested.
    Lstlisting,
}

impl CodeBlockNohookEnvironment {
    /// The value's name, as the settings write it and as LaTeX names the
    /// environment: `verbatim` or `lstlisting`.
    pub fn as_str(self) -> &'static str {
        match self {
            CodeBlockNohookEnvironment::Verbatim => "verbatim",
            CodeBlockNohookEnvironment::Lstlisting => "lstlisting",
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn latex_text_refuses_a_comment_and_accepts_an_escaped_percent() {
        assert!(LatexText::new("\\unskip~").is_ok());
        assert!(LatexText::new("50\\%").is_ok());
        assert!(LatexText::new("a\\\\\\%b").is_ok());
        let refused = LatexText::new("a\\\\%b").unwrap_err();
        assert_eq!(refused.at, 3);
    }

    #[test]
    fn the_schema_pattern_of_latex_text_agrees_with_the_reader() {
        let pattern = regex::Regex::new(LATEX_TEXT_PATTERN).unwrap();
        for text in ["", "\\centering", "50\\%", "a\\\\\\%b", "x\\", "%", "a%b", "a\\\\%b", "\n%", "\\\n%"] {
            assert_eq!(pattern.is_match(text), LatexText::new(text).is_ok(), "{text:?}");
        }
    }

    #[test]
    fn a_placement_holds_only_placement_letters() {
        for letters in ["", "h", "tbph", "!htbpH"] {
            assert_eq!(FloatPlacement::new(letters).unwrap().as_str(), letters);
        }
        assert!(FloatPlacement::new("[t]").is_err());
        let pattern = regex::Regex::new(FLOAT_PLACEMENT_PATTERN).unwrap();
        for letters in ["", "tbph", "!H", "[t]", "x"] {
            assert_eq!(pattern.is_match(letters), FloatPlacement::new(letters).is_ok(), "{letters:?}");
        }
    }
}
