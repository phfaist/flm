//! How the text backend draws a heading's rule
//! (`flm_core::stdlib::backends::text`): the rule under a level 1 or level 2
//! heading is as wide as the title *measures* in display columns, which is not
//! the number of characters it is written with, and is drawn with `=` and `-`,
//! or with `═` and `─` under the render option `heading_rules: unicode`, which
//! leaves the `#` prefix of a deeper heading as it is; a heading that wraps
//! gets a rule as wide as its widest printed line.

mod common;

use std::sync::Arc;

use flm_core::core::registry::FlmRegistry;
use flm_core::layout::display_width;
use flm_core::stdlib::backends::pres::{self, HeadingPayload};
use flm_core::stdlib::backends::text::{Emitted, HeadingRules, TextRenderOptions};

use common::lowering::{PresSite, emit_trees_under, registry};

/// A registry to stage presentation nodes against.
fn vocabulary() -> Arc<FlmRegistry> {
    registry(Vec::new(), Vec::new())
}

/// The text of an emission that ran and reported nothing.
fn text_of(emitted: &Emitted) -> String {
    assert!(emitted.diags.is_empty(), "{}", emitted.diags.render_all());
    emitted.output.as_ref().expect("the emission ran").text.clone()
}

/// The text printed for a heading of `level` reading `title`, its rules
/// drawn with `rules`.
fn printed_heading(level: u8, title: &str, rules: HeadingRules) -> String {
    let mut site = PresSite::new(&vocabulary());
    let text = site.text(title);
    let heading =
        site.pres(pres::BLOCK_HEADING, HeadingPayload { name: flm_core::model::names::Name::from("section"), level, in_toc: true, anchor: None, number: None }, vec![text]);
    let tree = site.finish(vec![heading]);
    let options = TextRenderOptions { width: None, heading_rules: rules, ..TextRenderOptions::default() };
    text_of(&emit_trees_under(vec![tree], &options))
}

/// The two printed lines of a heading of `level` reading `title`.
fn heading(level: u8, title: &str) -> (String, String) {
    let printed = printed_heading(level, title, HeadingRules::Ascii);
    let mut lines = printed.lines();
    let title_line = lines.next().expect("the title line").to_string();
    let rule = lines.next().expect("the rule").to_string();
    (title_line, rule)
}

#[test]
fn the_rule_is_as_wide_as_the_title_measures_in_display_columns() {
    for (level, mark) in [(1u8, '='), (2, '-')] {
        for title in ["Introduction", "日本語 Title", "Café", "família 👨‍👩‍👧"] {
            let (printed, rule) = heading(level, title);
            assert_eq!(printed, title);
            assert_eq!(rule, mark.to_string().repeat(display_width(title) as usize), "{title:?}");
        }
    }
}

#[test]
fn a_title_whose_columns_and_characters_differ_gets_the_wider_rule() {
    let title = "日本語 Title";
    // Twelve columns, nine characters: the rule follows the measure.
    assert_eq!(display_width(title), 12);
    assert_eq!(title.chars().count(), 9);
    assert_eq!(heading(1, title).1.chars().count(), 12);
}

#[test]
fn unicode_rules_draw_double_and_single_lines_as_wide_as_the_title() {
    for (level, mark) in [(1u8, '═'), (2, '─')] {
        for title in ["Introduction", "日本語 Title"] {
            let printed = printed_heading(level, title, HeadingRules::Unicode);
            let rule = mark.to_string().repeat(display_width(title) as usize);
            assert_eq!(printed, format!("{title}\n{rule}\n"), "{title:?}");
            // A box-drawing character is one display column wide.
            assert_eq!(display_width(&rule), display_width(title));
        }
    }
}

#[test]
fn unicode_rules_leave_the_hash_prefix_of_a_deeper_heading_unchanged() {
    for (level, prefix) in [(3u8, "### "), (4, "#### "), (5, "##### ")] {
        let ascii = printed_heading(level, "Deep", HeadingRules::Ascii);
        assert_eq!(ascii, format!("{prefix}Deep\n"));
        assert_eq!(printed_heading(level, "Deep", HeadingRules::Unicode), ascii);
    }
}

#[test]
fn a_heading_that_wraps_gets_a_rule_as_wide_as_its_widest_line() {
    let title = "Bounds on the distance of approximate quantum error-correcting codes";
    assert_eq!(display_width(title), 68);
    for (level, mark) in [(1u8, '='), (2, '-')] {
        let mut site = PresSite::new(&vocabulary());
        let text = site.text(title);
        let heading = site.pres(
            pres::BLOCK_HEADING,
            HeadingPayload { name: flm_core::model::names::Name::from("section"), level, in_toc: true, anchor: None, number: None },
            vec![text],
        );
        let tree = site.finish(vec![heading]);
        let options = TextRenderOptions { width: Some(40), ..TextRenderOptions::default() };
        let printed = text_of(&emit_trees_under(vec![tree], &options));
        let lines: Vec<&str> = printed.lines().collect();
        let (rule, title_lines) = lines.split_last().expect("a rule under the title");
        assert_eq!(title_lines.len(), 2, "{printed}");
        let widest = title_lines.iter().map(|line| display_width(line)).max().expect("a line");
        assert!(widest <= 40, "{printed}");
        assert_eq!(*rule, mark.to_string().repeat(widest as usize), "{printed}");
    }
}
