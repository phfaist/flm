//! Mirrors [`flm_core::stdlib::backends::text::construct`]: the text
//! backend's two construct elements, which a rule's body on the `text`
//! backend stages as any presentation element, and declares with
//! [`LoweringDecl::produces`](crate::api::core::lowering::LoweringDecl::produces).
//! The module holds names only. What differs: the payload types are not
//! mirrored; the payload crosses as data.
//!
//! The payloads' data forms (an optional field may be left out):
//!
//! | Element | Payload | Content |
//! |---|---|---|
//! | [`FLUSH_RIGHT`] | `{}` | its children, inline content set on one line at the right edge of the line, or four columns after what precedes it where it does not fit there |
//! | [`RULED`] | `{ above?, below? }` | its children, a run of blocks set on lines of their own, between rule lines as wide as their widest printed line |
//!
//! `above` and `below` say whether a rule line stands above and under the
//! body (`false` when left out). The rule's character is the one of a heading
//! at the root level (the setting `text.heading_rules`), and the rule lines
//! carry the style mark `rule`.
//!
//! ```text
//! lw.pres_tree(cx, { element: RULED, payload: { above: true, below: true },
//!                    children: [{ element: PAR, children: [{ text: "Title" }] }] })
//! ```
//!
//! writes `Title` between two lines of `=====`.

/// Mirrors [`FLUSH_RIGHT`](flm_core::stdlib::backends::text::construct::FLUSH_RIGHT):
/// `flm.pres.text.flush-right`, inline content set at the right edge of its
/// line. Nothing differs.
pub const FLUSH_RIGHT: &str = flm_core::stdlib::backends::text::construct::FLUSH_RIGHT;

/// Mirrors [`RULED`](flm_core::stdlib::backends::text::construct::RULED):
/// `flm.pres.text.ruled`, a run of blocks set between rule lines. Nothing
/// differs.
pub const RULED: &str = flm_core::stdlib::backends::text::construct::RULED;
