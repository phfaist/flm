//! The starter documents shipped with the app: one table, [`SHIPPED`], which File > New and
//! the welcome window list in its order.
//!
//! To add a shipped starter:
//!
//! 1. Add its file `NAME.flm` to the folder `starters/` of the crate. Its text may hold the
//!    four variables that the copy replaces (`@@NAME@@`, `@@DATE@@`,
//!    `@@NAME_YAML_SQ_ESCAPED@@`, `@@DATE_YAML_SQ_ESCAPED@@`; see
//!    [`replaced`](super::replaced)). A variable for the front matter is written between
//!    single quotation marks, as in `title: '@@NAME_YAML_SQ_ESCAPED@@'`.
//! 2. Add one entry to [`SHIPPED`], where the starter is to stand in the list. The first entry
//!    is the starter that Cmd/Ctrl+N makes.
//! 3. Run the script `make-thumbnails.sh` of the crate, which makes the starter's thumbnail
//!    ([`Shipped::thumbnail`]), and commit the picture.
//!
//! No other source file changes. The fields of an entry ([`Shipped`]):
//!
//! - `key`: the starter's internal name, the `NAME` of its file, from which the identifiers
//!   of its item of *File > New* and of its card's request in the welcome window are made
//!   (`starter:KEY`), and the name of its thumbnail. It must differ from the key of every
//!   other entry (a test checks this), and is written in lowercase ASCII letters, digits
//!   and hyphens, such as `lecture-notes`;
//! - `name`: the starter's name, as *File > New* and the card of the welcome window show it;
//! - `file_name`: the name that the dialog for saving suggests for the new document,
//!   without `.flm`;
//! - `text`: the starter's text, written `include_str!("../../starters/NAME.flm")`, which
//!   embeds the file in the program.
//!
//! Changing the text of a shipped starter changes its file, and its thumbnail, which the
//! script makes again.

/// A starter document shipped with the app: one entry of [`SHIPPED`].
#[derive(Debug, PartialEq, Eq)]
pub struct Shipped {
    /// The internal name, unique in the table, of which the starter's identifier and the
    /// name of its thumbnail are made.
    pub key: &'static str,
    /// The name that *File > New* and the welcome window show.
    pub name: &'static str,
    /// The suggested name of a new document, without `.flm`.
    pub file_name: &'static str,
    /// The text, before its variables are replaced.
    pub text: &'static str,
}

impl Shipped {
    /// The address of the starter's thumbnail, relative to the welcome page: the picture
    /// `thumbnails/KEY.svg` of the folder `pages/` of the crate, which shows the upper
    /// part of the rendered document.
    pub fn thumbnail(&self) -> String {
        format!("thumbnails/{}.svg", self.key)
    }
}

/// The shipped starters, in the order of *File > New* and of the welcome window.
pub static SHIPPED: &[Shipped] = &[
    Shipped {
        key: "blank",
        name: "Blank document",
        file_name: "UntitledDocument",
        text: include_str!("../../starters/blank.flm"),
    },
    Shipped {
        key: "article",
        name: "Article",
        file_name: "UntitledArticle",
        text: include_str!("../../starters/article.flm"),
    },
    Shipped {
        key: "flm-tour",
        name: "Tour of FLM features",
        file_name: "UntitledFLMTour",
        text: include_str!("../../starters/flm-tour.flm"),
    },
];
