//! The constructors `flush_right` and `ruled` of `flm_core::layout`: where
//! they place their child, what they draw, and where they report the marks.

mod common;

use common::layout::assert_well_formed;
use flm_core::layout::{
    print, print_full, ColSpec, DocBuf, DocId, MarkId, PrintOutput, Profile, RawPolicy,
    TableFrame,
};

/// `(id, start_byte, end_byte, start_line, start_col, end_line, end_col)`
type Span = (u32, u32, u32, u32, u32, u32, u32);

fn spans(out: &PrintOutput) -> Vec<Span> {
    out.marks
        .iter()
        .map(|m| {
            (
                m.id.0,
                m.bytes.start as u32,
                m.bytes.end as u32,
                m.start.line,
                m.start.col,
                m.end.line,
                m.end.col,
            )
        })
        .collect()
}

fn run(buf: &DocBuf, root: DocId, width: Option<u32>) -> PrintOutput {
    let out = print_full(buf, root, &Profile::new(width));
    assert_well_formed(&out.text);
    assert_eq!(out.text, print(buf, root, &Profile::new(width)));
    out
}

fn render(buf: &DocBuf, root: DocId, width: Option<u32>) -> String {
    run(buf, root, width).text
}

/// `text(before)` followed by `flush_right(text(number), gap)`.
fn numbered(b: &mut DocBuf, before: &str, number: &str, gap: u16) -> DocId {
    let before = b.text(before);
    let number = b.text(number);
    let tag = b.flush_right(number, gap);
    b.concat(&[before, tag])
}

// -- flush_right --------------------------------------------------------------

#[test]
fn flush_right_ends_at_the_last_column_of_the_width() {
    let mut b = DocBuf::new();
    let d = numbered(&mut b, "E = mc^2", "(1)", 4);
    assert_eq!(render(&b, d, Some(20)), "E = mc^2         (1)\n");
    // The gap and the child fit exactly.
    assert_eq!(render(&b, d, Some(15)), "E = mc^2    (1)\n");
}

#[test]
fn flush_right_follows_after_the_gap_with_no_width() {
    let mut b = DocBuf::new();
    let d = numbered(&mut b, "E = mc^2", "(1)", 4);
    assert_eq!(render(&b, d, None), "E = mc^2    (1)\n");
}

#[test]
fn flush_right_follows_after_the_gap_where_it_does_not_fit() {
    let mut b = DocBuf::new();
    let d = numbered(&mut b, "E = mc^2", "(1)", 4);
    assert_eq!(render(&b, d, Some(14)), "E = mc^2    (1)\n");
    // A line already past the width.
    let d = numbered(&mut b, "a formula wider than the width", "(2)", 4);
    assert_eq!(render(&b, d, Some(10)), "a formula wider than the width    (2)\n");
}

/// Under an indentation and a prefix the right edge is still the profile's
/// width: the columns of the indentation count among the columns before the
/// child.
#[test]
fn flush_right_under_an_indentation_and_a_prefix() {
    let mut b = DocBuf::new();
    let line = numbered(&mut b, "abc", "(1)", 4);
    let nested = b.nest(2, line);
    let quoted = b.prefix("> ", nested);
    assert_eq!(render(&b, quoted, Some(20)), ">   abc          (1)\n");
    assert_eq!(render(&b, quoted, None), ">   abc    (1)\n");
}

/// At the start of a line nothing precedes the child: it ends at the right
/// edge where it fits, and starts after the indentation with no gap where the
/// profile has no width.
#[test]
fn flush_right_at_the_start_of_a_line() {
    let mut b = DocBuf::new();
    let x = b.text("x");
    let br = b.hardline();
    let number = b.text("(1)");
    let tag = b.flush_right(number, 4);
    let d = b.concat(&[x, br, tag]);
    let d = b.nest(2, d);
    assert_eq!(render(&b, d, Some(10)), "  x\n       (1)\n");
    assert_eq!(render(&b, d, None), "  x\n  (1)\n");
}

/// The space of an unbroken `line` just before the node is replaced by the
/// node's own spaces.
#[test]
fn flush_right_replaces_an_unbroken_space_before_it() {
    let mut b = DocBuf::new();
    let ab = b.text("ab");
    let sp = b.line();
    let number = b.text("(1)");
    let tag = b.flush_right(number, 4);
    let d = b.concat(&[ab, sp, tag]);
    assert_eq!(render(&b, d, None), "ab    (1)\n");
    let g = b.group(d);
    assert_eq!(render(&b, g, Some(10)), "ab     (1)\n");
    // The fitting scan does not count that space either: the group stays
    // flat where the gap and the child fit after "ab".
    assert_eq!(render(&b, g, Some(9)), "ab    (1)\n");
    assert_eq!(render(&b, g, Some(8)), "ab\n     (1)\n");
}

/// The child's break opportunities print as spaces, even at a width.
#[test]
fn flush_right_sets_its_child_on_one_line() {
    let mut b = DocBuf::new();
    let eq = b.text("eq");
    let words = b.fill_words("(see the text)");
    let tag = b.flush_right(words, 2);
    let d = b.concat(&[eq, tag]);
    assert_eq!(render(&b, d, Some(8)), "eq  (see the text)\n");
}

/// The fitting scan counts the node as an atom of the gap and the child's
/// width: the last word of a paragraph moves to the next line with the
/// number.
#[test]
fn the_fitting_scan_counts_the_gap_and_the_child() {
    let mut b = DocBuf::new();
    let words = b.fill_words("aa bb cc");
    let number = b.text("(12)");
    let tag = b.flush_right(number, 4);
    let d = b.concat(&[words, tag]);
    assert_eq!(render(&b, d, Some(12)), "aa bb\ncc      (12)\n");
    assert_eq!(render(&b, d, Some(16)), "aa bb cc    (12)\n");
}

/// Inside a table cell the right edge is the cell's width.
#[test]
fn flush_right_inside_a_table_cell() {
    let mut b = DocBuf::new();
    let numbered_cell = numbered(&mut b, "abc", "(1)", 2);
    let wide = b.text("a much longer cell");
    let t = b.table(
        &[ColSpec::left()],
        &[&[numbered_cell], &[wide]],
        0,
        TableFrame::Gutter,
        None,
    );
    assert_eq!(
        render(&b, t, Some(40)),
        "abc            (1)\na much longer cell\n"
    );
    assert_eq!(render(&b, t, None), "abc  (1)\na much longer cell\n");
}

/// A mark inside the child is reported where its text lands; a mark around
/// the node covers the child's text, not the spaces before it.
#[test]
fn flush_right_with_a_mark_inside() {
    let mut b = DocBuf::new();
    let eq = b.text("eq");
    let open = b.text("(");
    let n = b.text("12");
    let marked = b.mark(MarkId(1), n);
    let close = b.text(")");
    let number = b.concat(&[open, marked, close]);
    let tag = b.flush_right(number, 4);
    let around = b.mark(MarkId(0), tag);
    let d = b.concat(&[eq, around]);

    let out = run(&b, d, Some(20));
    assert_eq!(out.text, "eq              (12)\n");
    assert_eq!(
        spans(&out),
        vec![(0, 16, 20, 0, 16, 0, 20), (1, 17, 19, 0, 17, 0, 19)]
    );

    let out = run(&b, d, None);
    assert_eq!(out.text, "eq    (12)\n");
    assert_eq!(
        spans(&out),
        vec![(0, 6, 10, 0, 6, 0, 10), (1, 7, 9, 0, 7, 0, 9)]
    );
}

/// A child that prints nothing prints nothing and adds no space; a mark
/// inside it gets an empty span at the next content character.
#[test]
fn flush_right_of_a_child_that_prints_nothing() {
    let mut b = DocBuf::new();
    let ab = b.text("ab");
    let nothing = b.concat(&[]);
    let marked = b.mark(MarkId(3), nothing);
    let tag = b.flush_right(marked, 4);
    let cd = b.text("cd");
    let d = b.concat(&[ab, tag, cd]);
    for width in [Some(20), None] {
        let out = run(&b, d, width);
        assert_eq!(out.text, "abcd\n");
        assert_eq!(spans(&out), vec![(3, 2, 2, 0, 2, 0, 2)]);
    }
}

/// A child whose printing is one empty line, a raw block of two line breaks,
/// prints nothing too: the node, the fitting scan and the marks agree.
#[test]
fn flush_right_of_a_child_that_prints_an_empty_line() {
    let mut b = DocBuf::new();
    let breaks = b.raw("\n\n", RawPolicy::Indented);
    assert_eq!(render(&b, breaks, None), "\n");
    let ab = b.text("ab");
    let marked = b.mark(MarkId(3), breaks);
    let tag = b.flush_right(marked, 4);
    let cd = b.text("cd");
    let d = b.concat(&[ab, tag, cd]);
    let g = b.group(d);
    let out = run(&b, g, Some(4));
    assert_eq!(out.text, "abcd\n");
    assert_eq!(spans(&out), vec![(3, 2, 2, 0, 2, 0, 2)]);
}

#[cfg(debug_assertions)]
#[test]
#[should_panic]
fn a_line_break_inside_flush_right_panics_in_a_debug_build() {
    let mut b = DocBuf::new();
    let a = b.text("a");
    let br = b.hardline();
    let c = b.text("c");
    let child = b.concat(&[a, br, c]);
    let d = b.flush_right(child, 4);
    let _ = print(&b, d, &Profile::new(Some(20)));
}

// -- ruled --------------------------------------------------------------------

fn ruled_text(b: &mut DocBuf, s: &str, above: bool, below: bool) -> DocId {
    let child = b.text(s);
    b.ruled(child, '=', above, below, None)
}

#[test]
fn ruled_draws_a_rule_above_under_or_both() {
    let mut b = DocBuf::new();
    let above = ruled_text(&mut b, "Title", true, false);
    let under = ruled_text(&mut b, "Title", false, true);
    let both = ruled_text(&mut b, "Title", true, true);
    let neither = ruled_text(&mut b, "Title", false, false);
    assert_eq!(render(&b, above, Some(40)), "=====\nTitle\n");
    assert_eq!(render(&b, under, Some(40)), "Title\n=====\n");
    assert_eq!(render(&b, both, None), "=====\nTitle\n=====\n");
    assert_eq!(render(&b, neither, Some(40)), "Title\n");
}

/// The node is a block: it starts on a line of its own and ends its last
/// line.
#[test]
fn ruled_takes_lines_of_its_own() {
    let mut b = DocBuf::new();
    let before = b.text("before");
    let r = ruled_text(&mut b, "Title", false, true);
    let after = b.text("after");
    let d = b.concat(&[before, r, after]);
    assert_eq!(render(&b, d, Some(40)), "before\nTitle\n=====\nafter\n");
}

/// A child that wraps gets a rule as wide as its widest line.
#[test]
fn ruled_of_a_child_that_wraps() {
    let mut b = DocBuf::new();
    let words = b.fill_words("one two three four");
    let r = b.ruled(words, '-', true, true, None);
    assert_eq!(
        render(&b, r, Some(10)),
        "----------\none two\nthree four\n----------\n"
    );
    assert_eq!(
        render(&b, r, None),
        "------------------\none two three four\n------------------\n"
    );
}

/// Under an indentation and a prefix, the child wraps at the width they
/// leave, and every line, the rules included, is written after them; the
/// rule does not count the indentation.
#[test]
fn ruled_under_an_indentation() {
    let mut b = DocBuf::new();
    let words = b.fill_words("aa bb cc");
    let r = b.ruled(words, '-', false, true, None);
    let nested = b.nest(2, r);
    let quoted = b.prefix("> ", nested);
    assert_eq!(render(&b, quoted, Some(9)), ">   aa bb\n>   cc\n>   -----\n");
}

/// A blank line of the child is written with the indentation trimmed.
#[test]
fn a_blank_line_of_a_ruled_child() {
    let mut b = DocBuf::new();
    let one = b.text("one");
    let sep = b.blocksep(1);
    let two = b.text("two");
    let child = b.concat(&[one, sep, two]);
    let r = b.ruled(child, '~', false, true, None);
    let quoted = b.prefix("> ", r);
    assert_eq!(render(&b, quoted, Some(40)), "> one\n>\n> two\n> ~~~\n");
}

/// The rule lines are reported under the node's mark, one span per line;
/// a mark inside the child is reported where its text lands, as one span
/// over its lines; the spans come in the order of the output.
#[test]
fn the_rule_lines_under_the_mark() {
    let mut b = DocBuf::new();
    let ab = b.text("ab");
    let br = b.hardline();
    let cd = b.text("cd");
    let br2 = b.hardline();
    let e = b.text("e");
    let inner = b.concat(&[cd, br2, e]);
    let marked = b.mark(MarkId(1), inner);
    let child = b.concat(&[ab, br, marked]);
    let r = b.ruled(child, '=', true, true, Some(MarkId(5)));
    let d = b.nest(2, r);

    let out = run(&b, d, Some(40));
    assert_eq!(out.text, "  ==\n  ab\n  cd\n  e\n  ==\n");
    assert_eq!(
        spans(&out),
        vec![
            (5, 2, 4, 0, 2, 0, 4),
            (1, 12, 18, 2, 2, 3, 3),
            (5, 21, 23, 4, 2, 4, 4),
        ]
    );
}

/// A mark around the node covers the rule lines too.
#[test]
fn a_mark_around_a_ruled_node() {
    let mut b = DocBuf::new();
    let r = ruled_text(&mut b, "ab", true, true);
    let d = b.mark(MarkId(0), r);
    let out = run(&b, d, Some(40));
    assert_eq!(out.text, "==\nab\n==\n");
    assert_eq!(spans(&out), vec![(0, 0, 8, 0, 0, 2, 2)]);
}

/// A child that prints nothing makes the node print nothing: no rule and no
/// line break; a mark inside it gets an empty span at the next content
/// character.
#[test]
fn ruled_of_a_child_that_prints_nothing() {
    let mut b = DocBuf::new();
    let a = b.text("a");
    let nothing = b.concat(&[]);
    let marked = b.mark(MarkId(2), nothing);
    let r = b.ruled(marked, '=', true, true, Some(MarkId(5)));
    let c = b.text("c");
    let d = b.concat(&[a, r, c]);
    let out = run(&b, d, Some(40));
    assert_eq!(out.text, "ac\n");
    assert_eq!(spans(&out), vec![(2, 1, 1, 0, 1, 0, 1)]);
}

/// A child whose printing is one empty line, a raw block of two line breaks,
/// prints nothing too: the node, the fitting scan and the marks agree.
#[test]
fn ruled_of_a_child_that_prints_an_empty_line() {
    let mut b = DocBuf::new();
    let a = b.text("a");
    let sp = b.line();
    let breaks = b.raw("\n\n", RawPolicy::Indented);
    let marked = b.mark(MarkId(2), breaks);
    let r = b.ruled(marked, '=', true, true, Some(MarkId(5)));
    let c = b.text("c");
    let d = b.concat(&[a, sp, c, r]);
    let g = b.group(d);
    let out = run(&b, g, Some(40));
    assert_eq!(out.text, "a c\n");
    assert_eq!(spans(&out), vec![(2, 3, 3, 0, 3, 0, 3)]);
}

/// The fitting scan treats the node as a block, except where its child
/// prints nothing.
#[test]
fn the_fitting_scan_and_a_ruled_node() {
    let mut b = DocBuf::new();
    let a = b.text("a");
    let sp = b.line();
    let c = b.text("c");
    let empty = b.concat(&[]);
    let r_empty = b.ruled(empty, '=', true, true, None);
    let g = b.concat(&[a, sp, c, r_empty]);
    let g = b.group(g);
    assert_eq!(render(&b, g, Some(40)), "a c\n");

    let r = ruled_text(&mut b, "b", false, true);
    let g = b.concat(&[a, sp, c, r]);
    let g = b.group(g);
    assert_eq!(render(&b, g, Some(40)), "a\nc\nb\n=\n");
}

/// A limitation, pinned as it is: the child is printed apart and its lines
/// are written under the indentation, so a raw block of `RawPolicy::Exempt`
/// inside it is written under the indentation too.
#[test]
fn an_exempt_raw_block_inside_ruled_is_written_under_the_indentation() {
    let mut b = DocBuf::new();
    let raw = b.raw("x\n", RawPolicy::Exempt);
    let r = b.ruled(raw, '-', false, true, None);
    let d = b.nest(2, r);
    assert_eq!(render(&b, d, Some(40)), "  x\n  -\n");
    // Outside a ruled node, the same block starts at column 0.
    let d = b.nest(2, raw);
    assert_eq!(render(&b, d, Some(40)), "x\n");
}

#[cfg(debug_assertions)]
#[test]
#[should_panic]
fn a_rule_character_of_another_width_panics_in_a_debug_build() {
    let mut b = DocBuf::new();
    let t = b.text("Title");
    let _ = b.ruled(t, '\t', false, true, None);
}
