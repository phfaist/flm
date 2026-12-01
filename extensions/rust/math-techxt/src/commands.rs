//! The extension's own category of techxt definitions, `math-techxt`: five
//! commands of mathematics that techxt does not define and that formulas
//! written for LaTeX use ([`NAMES`]).
//!
//! - `\llangle` (⟪) and `\rrangle` (⟫), the double angle brackets, classed as
//!   an opening and a closing delimiter as techxt classes `\langle` and
//!   `\rangle`, so that `\llangle x \rrangle` hugs its content; after a sizing
//!   command (`\left\llangle`, `\bigr\rrangle`) each is read as `\langle` and
//!   `\rangle` are.
//! - `\mathopen{…}` and `\mathclose{…}`, each with one argument, whose atoms
//!   are classed as opening or closing delimiters; an empty argument, as in
//!   `\mathopen{}`, renders nothing.
//! - `\mkern`, followed by one length written without braces (`\mkern 1.5mu`,
//!   `\mkern -1.8mu`), renders nothing, as techxt's `\hspace` does. The length
//!   is read by [`LengthArgumentParser`].
//!
//! Each is visible in math mode only. [`definitions`](super::vocabulary::definitions)
//! pushes the category first, under techxt's notation categories, so that a
//! definition techxt gives one of the names shadows the extension's.

use techxt::convert::{Latexlike, MathMode};
use techxt::def::{Category, MacroDef, TextHandler, TextRule};
use techxt::flow::{Flow, FlowItem};
use techxt::mathfmt::{Atom, AtomClass};
use techxt::render::{NodeView, RenderCx, RenderError};
use techxt::techy::core::constructs::{
    ArgumentParser, ConstructParserResult, MissingMandatoryArgument, ParseContext, ParsedArgumentNodes,
    marker_scan_state_delta, scan_argument_noise, stage_pre_space,
};
use techxt::techy::core::node::{ContentNodes, NodeKind};
use techxt::techy::core::specs::ArgumentSpec;
use techxt::techy::core::token::{TokenEdge, TokenKind};
use techxt::techy::source::TextContent;

/// The name of the extension's category of definitions: `math-techxt`.
pub const CATEGORY: &str = "math-techxt";

/// `\llangle`, the left double angle bracket ⟪ (U+27EA).
const LLANGLE: &str = "llangle";

/// `\rrangle`, the right double angle bracket ⟫ (U+27EB).
const RRANGLE: &str = "rrangle";

/// `\mathopen{…}`, whose argument's atoms are opening delimiters.
const MATHOPEN: &str = "mathopen";

/// `\mathclose{…}`, whose argument's atoms are closing delimiters.
const MATHCLOSE: &str = "mathclose";

/// `\mkern`, a kern of one length, which renders nothing.
const MKERN: &str = "mkern";

/// The macros of the category [`CATEGORY`], each without its backslash: the
/// names the category defines, and the names the feature declares in math mode
/// whatever category of the converter's definitions defines them.
pub const NAMES: [&str; 5] = [LLANGLE, RRANGLE, MATHOPEN, MATHCLOSE, MKERN];

/// The name of the argument of `\mathopen` and `\mathclose`.
const CONTENT: &str = "content";

/// The name of the argument of `\mkern`.
const LENGTH: &str = "length";

/// The class pair of an opening delimiter, as techxt gives `\langle`.
const OPENING: (AtomClass, AtomClass) = (AtomClass::Open, AtomClass::Open);

/// The class pair of a closing delimiter, as techxt gives `\rangle`.
const CLOSING: (AtomClass, AtomClass) = (AtomClass::Close, AtomClass::Close);

/// The category [`CATEGORY`]: the macros of [`NAMES`], each visible in math
/// mode only.
pub fn category() -> Category<Latexlike> {
    let mut category = Category::new(CATEGORY);
    for (name, text, cls) in [(LLANGLE, "\u{27ea}", OPENING), (RRANGLE, "\u{27eb}", CLOSING)] {
        category.add_macro(MacroDef::new(name).rule(handler(Delimiter { text, cls })).math_mode_only());
    }
    for (name, cls) in [(MATHOPEN, OPENING), (MATHCLOSE, CLOSING)] {
        category.add_macro(MacroDef::new(name).arg("m", CONTENT).rule(handler(Classed { cls })).math_mode_only());
    }
    category.add_macro(
        MacroDef::new(MKERN)
            .arg_spec(ArgumentSpec::new(LengthArgumentParser, LENGTH))
            .rule(TextRule::Skip)
            .math_mode_only(),
    );
    category
}

/// The rule that renders through `handler`.
fn handler(handler: impl TextHandler + 'static) -> TextRule {
    TextRule::Handler(std::sync::Arc::new(handler))
}

/// A delimiter of a fixed text and class: `\llangle`, `\rrangle`.
#[derive(Debug)]
struct Delimiter {
    /// The delimiter's character.
    text: &'static str,
    /// What it presents to its neighbours on each side.
    cls: (AtomClass, AtomClass),
}

impl TextHandler for Delimiter {
    /// One atom of the delimiter's class inside a formula rendered in techxt's
    /// `Fancy` mode, where atoms are joined with TeX's spacing; the delimiter's
    /// text elsewhere.
    fn render(&self, _node: NodeView<'_>, cx: &mut RenderCx<'_, '_>) -> Result<Flow, RenderError> {
        if !(cx.state().in_math() && cx.options().math_mode == MathMode::Fancy) {
            return Ok(Flow::text(self.text));
        }
        let mut flow = Flow::new();
        flow.push(FlowItem::MathAtom(Atom::from_text(self.text, self.cls)));
        Ok(flow)
    }
}

/// `\mathopen{…}` and `\mathclose{…}`: the argument, each of its atoms given
/// one class.
#[derive(Debug)]
struct Classed {
    /// The class pair every atom of the argument presents.
    cls: (AtomClass, AtomClass),
}

impl TextHandler for Classed {
    fn render(&self, _node: NodeView<'_>, cx: &mut RenderCx<'_, '_>) -> Result<Flow, RenderError> {
        let rendered = cx.arg(CONTENT)?.unwrap_or_default();
        let mut flow = Flow::new();
        for item in rendered.into_items() {
            flow.push(match item {
                FlowItem::MathAtom(atom) => FlowItem::MathAtom(Atom { cls: self.cls, ..atom }),
                other => other,
            });
        }
        Ok(flow)
    }
}

/// The units of a TeX length, which TeX reads in any letter case.
const UNITS: [&str; 12] = ["pt", "pc", "in", "bp", "cm", "mm", "dd", "cc", "sp", "em", "ex", "mu"];

/// The argument parser of a TeX length written without braces, as `\mkern`
/// takes it: optional signs (`+` or `-`), each after optional spaces; a
/// number, its digits with at most one decimal point (`.` or `,`) and at least
/// one digit, written without spaces; optional spaces; and a unit of
/// [`UNITS`], its two letters written without a space. `1.5mu`, `-1.8mu`,
/// `- 3 mu` and `.5em` are lengths.
///
/// The argument is mandatory. When no length follows, the parser reports a
/// missing mandatory argument (techy's `MissingMandatoryArgument`, at techy's
/// recovery policy), consumes nothing, and what follows is read as the
/// formula's content. The argument's content is one characters node, the
/// length as written.
#[derive(Debug)]
pub struct LengthArgumentParser;

/// Where a length is read up to.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Reading {
    /// The optional signs.
    Signs,
    /// The number, with whether a decimal point and whether a digit are
    /// read.
    Number { point: bool, digit: bool },
    /// The first letter of the unit.
    Unit(char),
    /// The whole length.
    Done,
}

impl Reading {
    /// What reading `c` after the length read up to `self` leads to, `c`
    /// having spaces before it or not; `None` when `c` does not continue the
    /// length.
    fn next(self, c: char, spaced: bool) -> Option<Reading> {
        let decimal_point = c == '.' || c == ',';
        match self {
            Reading::Signs if c == '+' || c == '-' => Some(Reading::Signs),
            Reading::Signs if c.is_ascii_digit() => Some(Reading::Number { point: false, digit: true }),
            Reading::Signs if decimal_point => Some(Reading::Number { point: true, digit: false }),
            Reading::Number { point, .. } if !spaced && c.is_ascii_digit() => Some(Reading::Number { point, digit: true }),
            Reading::Number { point: false, digit } if !spaced && decimal_point => Some(Reading::Number { point: true, digit }),
            // A number without a digit, `.` alone, is no number.
            Reading::Number { digit: true, .. } if c.is_ascii_alphabetic() => Some(Reading::Unit(c)),
            Reading::Unit(first) if !spaced && is_unit(first, c) => Some(Reading::Done),
            _ => None,
        }
    }
}

/// Whether the letters `first` and `second` spell a unit of [`UNITS`], in any
/// letter case.
fn is_unit(first: char, second: char) -> bool {
    let unit = [first.to_ascii_lowercase(), second.to_ascii_lowercase()];
    UNITS.iter().any(|known| known.chars().eq(unit))
}

impl ArgumentParser<Latexlike> for LengthArgumentParser {
    fn parse_argument(
        &self,
        cx: &mut ParseContext<'_, '_, Latexlike>,
        spec: &ArgumentSpec<Latexlike>,
    ) -> ConstructParserResult<Latexlike, Option<ParsedArgumentNodes<Latexlike>>> {
        let mut noise = scan_argument_noise(cx)?;
        // The length's characters are read as raw characters, as a marker's
        // are: no specials trigger, group delimiter or command escape claims
        // one.
        let scan_state = cx.derive_state(&marker_scan_state_delta())?;
        let mut reading = Reading::Signs;
        let mut first = None;
        let mut end = None;
        while reading != Reading::Done {
            let Some(token) = cx.probe_token(&scan_state)? else { break };
            let TokenKind::Char(c) = cx.tokens.token_kind(&token) else { break };
            let spaced = cx.tokens.position_at(&token, TokenEdge::StartBeforePreSpace)
                != cx.tokens.position_at(&token, TokenEdge::Start);
            let Some(next) = reading.next(c, spaced) else { break };
            reading = next;
            if first.is_none() {
                first = Some(token.clone());
            }
            end = Some(cx.tokens.position_at(&token, TokenEdge::EndPastPostSpace));
            cx.tokens.move_to(&token, TokenEdge::EndPastPostSpace);
        }
        let (Reading::Done, Some(first), Some(end)) = (reading, first, end) else {
            let at = match noise.next.as_ref() {
                Some(token) => cx.tokens.source_span_of(token),
                None => cx.here(),
            };
            cx.recover(MissingMandatoryArgument::new(spec.name.as_deref().map(String::from)), at)?;
            noise.rewind(cx);
            return Ok(None);
        };
        stage_pre_space(cx, &mut noise.nodes, &first)?;
        let start = cx.tokens.position_at(&first, TokenEdge::Start);
        let span = cx.source_span_within(&start, &end)?;
        let kind = NodeKind::chars(TextContent::Spanned(span.span()));
        let state = std::sync::Arc::clone(&cx.state);
        let node = cx.stage_node(kind, span.clone(), state, Vec::new()).map_err(|error| cx.implementation_error(error, span))?;
        // The region is the noise, then the length, which is the content.
        let index = noise.nodes.len() as u32;
        noise.nodes.push(node);
        Ok(Some(ParsedArgumentNodes::new(noise.nodes, ContentNodes::InRegion(index..index + 1), ())))
    }

    /// The argument is mandatory: absent is a diagnosed recovery.
    fn can_match_empty(&self) -> bool {
        false
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_category_defines_the_names_and_nothing_else() {
        let category = category();
        let names: Vec<&str> = category.macros().map(MacroDef::name).collect();
        assert_eq!(names, NAMES);
        assert_eq!(category.environments().count() + category.specials().count(), 0);
    }

    /// Whether `text` is read as a whole length.
    fn reads(text: &str) -> bool {
        let mut reading = Reading::Signs;
        let mut spaced = false;
        for c in text.chars() {
            if c == ' ' {
                spaced = true;
                continue;
            }
            let Some(next) = reading.next(c, spaced) else { return false };
            reading = next;
            spaced = false;
        }
        reading == Reading::Done
    }

    #[test]
    fn a_length_is_signs_a_number_and_a_unit() {
        for length in ["1.5mu", "-1.8mu", "- 3 mu", "+-2MU", ".5em", "3,5pt", "12 sp"] {
            assert!(reads(length), "{length}");
        }
        for text in ["mu", ".mu", "1.5", "1 .5mu", "1.5m u", "1.2.3mu", "1.5xy", "--"] {
            assert!(!reads(text), "{text}");
        }
    }
}
