//! The stylesheet of the [`toc`](super) feature on the `html` backend,
//! `flm.toc.style` ([`stylesheet`]), and the markup it selects on.
//!
//! On the HTML page the table of contents is written with the same
//! presentation elements as on every other output ([`rules`](super::rules)),
//! and the HTML backend writes them as its HTML contract states (see
//! [`CONVENTIONS`](crate::stdlib::backends::html::CONVENTIONS)): the block of
//! role `flm.toc` is a `<nav>` carrying the role `doc-toc`, the title a heading
//! element of the level of its heading kind, each list a `<ul>`,
//! each entry an `<li>` holding the link to its heading, the number in a span
//! of role `flm.toc.entry.number` and the title in a span of role
//! `flm.toc.entry.title`. Each `<li>` carries its heading's level as
//! `data-flm-level`, the attribute the heading itself carries, so that one
//! selector `[data-flm-level="N"]` matches the headings of level N and their
//! entries. For `\section{One}\subsection{Two}` under numbering:
//!
//! ```html
//! <nav class="flm-pres-block flm-toc" role="doc-toc" data-flm-kind="toc">
//!   <h1 class="flm-pres-block--heading" data-flm-heading="backmatter" data-flm-level="1" data-flm-toc="false"><span class="flm-pres-span flm-heading-title">Contents</span></h1>
//!   <ul class="flm-pres-list" data-flm-kind="unnumbered toc">
//!     <li data-flm-level="1"><a class="flm-pres-link" href="#sec--One" data-flm-kind="toc"><span class="flm-pres-span flm-toc-entry-number">1</span> <span class="flm-pres-span flm-toc-entry-title">One</span></a>
//!       <ul class="flm-pres-list" data-flm-kind="unnumbered toc">
//!         <li data-flm-level="2"><a class="flm-pres-link" href="#sec--Two" data-flm-kind="toc"><span class="flm-pres-span flm-toc-entry-number">1.1</span> <span class="flm-pres-span flm-toc-entry-title">Two</span></a></li>
//!       </ul>
//!     </li>
//!   </ul>
//! </nav>
//! ```
//!
//! The rules of the root ([`RootRule`](super::rules::RootRule),
//! [`UntitledRule`](super::rules::UntitledRule)) require the feature's style
//! identifier [`STYLE`] (`flm.toc.style`), which on this backend names the
//! stylesheet: one cascade layer that removes the list markers, indents each
//! nested list and leaves a space below the table, the indentation and the
//! space custom properties it declares (`--flm-toc-indent`,
//! `--flm-toc-space-below`). It sets structure only; a page that wants another
//! presentation adds a stylesheet of its own, or replaces this one through the
//! render option
//! [`definitions`](crate::stdlib::backends::html::HtmlRenderOptions::definitions).

use crate::core::registry::{BuildError, DefContent, FeatureBuilder, StyleDef};
use crate::model::names::Name;

use super::STYLE;

/// The feature's style definition, `flm.toc.style` ([`STYLE`]): the lists
/// without a marker, each nested list indented and a space below the table, in
/// one cascade layer, with the indentation and the space custom properties it
/// declares (`--flm-toc-indent`, `--flm-toc-space-below`). The
/// space after an entry's number is text the entry's rule writes, not a rule
/// of the stylesheet. See the [module documentation](self).
pub fn stylesheet() -> StyleDef {
    StyleDef {
        id: Name::from(STYLE),
        content: vec![DefContent::Inline(String::from(include_str!("css/toc.css")))],
        docs: String::from(
            "the lists of the table of contents without a marker, each nested list indented, and a \
             space after an entry's number",
        ),
    }
}

/// Registers the stylesheet ([`stylesheet`]).
///
/// # Errors
///
/// The [`BuildError`] of the registry builder when a declaration is made
/// outside the registration round that accepts it.
pub(super) fn register(b: &mut FeatureBuilder<'_>) -> Result<(), BuildError> {
    b.style_def(stylesheet())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_stylesheet_names_itself_and_is_one_layer() {
        let style = stylesheet();
        assert_eq!(style.id.as_str(), STYLE);
        let [DefContent::Inline(css)] = style.content.as_slice() else { panic!("one inline part") };
        assert_eq!(css.lines().next(), Some("/* flm.toc.style */"));
        assert_eq!(css.matches("@layer flm {").count(), 1);
    }
}
