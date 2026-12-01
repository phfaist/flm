//! The construct elements of the text backend
//! (`flm_core::stdlib::backends::text::construct`): their registration by the
//! `text` feature, their payloads through the serialization, and how the
//! emitter prints them from a lowered tree.

mod common;

use std::sync::Arc;

use techy::core::node::{BuildId, NodeTree};

use flm_core::core::registry::FlmRegistry;
use flm_core::dump::diag::expect;
use flm_core::lang::{Flm, FlmNodeExt, PresPayload};
use flm_core::model::options::TypeKey;
use flm_core::stdlib::backends::pres::{self, ParPayload, SpanPayload, SpanStyle};
use flm_core::stdlib::backends::text::construct::{
    self, FLUSH_RIGHT, FlushRightPayload, RULED, RuledPayload, payload_readers,
};
use flm_core::stdlib::backends::text::{
    self as text, Emitted, HeadingRules, TextOutput, TextRenderOptions, TextStyle,
    native_elements,
};

use common::dump::round_trip_value;
use common::lowering::{PresSite, emit_tree, emit_trees_under, registry};

/// A registry to stage presentation nodes against.
fn vocabulary() -> Arc<FlmRegistry> {
    registry(Vec::new(), Vec::new())
}

/// A paragraph over `children`.
fn par_of(site: &mut PresSite, children: Vec<BuildId>) -> BuildId {
    site.pres(pres::PAR, ParPayload::default(), children)
}

/// A paragraph over one text.
fn par(site: &mut PresSite, text: &str) -> BuildId {
    let text = site.text(text);
    par_of(site, vec![text])
}

/// A `flm.pres.text.flush-right` node over one text.
fn flush_right(site: &mut PresSite, text: &str) -> BuildId {
    let text = site.text(text);
    site.pres(FLUSH_RIGHT, FlushRightPayload, vec![text])
}

/// A `flm.pres.text.ruled` node over `body`.
fn ruled(site: &mut PresSite, above: bool, below: bool, body: Vec<BuildId>) -> BuildId {
    site.pres(RULED, RuledPayload { above, below }, body)
}

/// The output of an emission that ran and reported nothing.
fn out(emitted: &Emitted) -> &TextOutput {
    assert!(emitted.diags.is_empty(), "{}", emitted.diags.render_all());
    emitted.output.as_ref().expect("the emission ran")
}

/// The style marks of `style` in `output`, as the text each covers.
fn styled<'o>(output: &'o TextOutput, style: &TextStyle) -> Vec<&'o str> {
    output
        .styles
        .iter()
        .filter(|mark| mark.style == *style)
        .map(|mark| output.style_slice(mark))
        .collect()
}

/// A paragraph reading `formula`, then a number set flush right.
fn numbered(formula: &str, number: &str) -> Arc<NodeTree<Flm>> {
    let mut site = PresSite::new(&vocabulary());
    let formula = site.text(formula);
    let number = flush_right(&mut site, number);
    let par = par_of(&mut site, vec![formula, number]);
    site.finish(vec![par])
}

// --- registration ----------------------------------------------------------------------------

#[test]
fn the_text_feature_registers_both_elements_as_its_own() {
    let registry = vocabulary();
    for (name, payload) in
        [(FLUSH_RIGHT, TypeKey::of::<FlushRightPayload>()), (RULED, TypeKey::of::<RuledPayload>())]
    {
        let entry = registry.presentation_element(name).expect("registered");
        assert_eq!(entry.owner.as_str(), text::FEATURE_NAME);
        assert_eq!(entry.payload, payload);
        // The text backend writes it natively; it is not part of the shared
        // vocabulary.
        assert!(native_elements().iter().any(|element| element.as_str() == name));
        assert!(!pres::ALL.contains(&name));
    }
    assert_eq!(construct::ALL, [FLUSH_RIGHT, RULED]);
}

/// Writes a node extension carrying `payload` and reads it back through the
/// construct elements' payload readers.
fn round_trip<P: PresPayload + 'static>(element: &str, payload: P) {
    let registry = vocabulary();
    let spec = registry.presentation_element(element).expect("registered").element.clone();
    let projection = payload.project();
    let ext = FlmNodeExt::new(Arc::clone(&spec)).with_payload(Arc::new(payload));
    let (written, read) = round_trip_value(registry.lang(), vec![spec], payload_readers(), ext);
    assert_eq!(common::dump::field(&written, "payload"), Some(&projection));
    let read = read.expect("the extension reads back").payload.expect("with its payload");
    assert!(read.downcast_ref::<P>().is_some(), "the payload reads back as its type");
    assert_eq!(read.project(), projection);
}

#[test]
fn both_payloads_read_back_through_a_reading_session() {
    round_trip(FLUSH_RIGHT, FlushRightPayload);
    round_trip(RULED, RuledPayload { above: true, below: false });
    round_trip(RULED, RuledPayload { above: false, below: true });
}

// --- flush-right ----------------------------------------------------------------------------

#[test]
fn a_flush_right_node_ends_at_the_last_column_of_the_width() {
    let emitted = emit_tree(numbered("E = mc^2", "(1)"), Some(20));
    assert_eq!(out(&emitted).text, "E = mc^2         (1)\n");
}

#[test]
fn a_flush_right_node_follows_after_the_gap_with_no_width_or_no_room() {
    // One atom, which cannot break: 13 columns with the gap and the number.
    for width in [None, Some(12)] {
        let emitted = emit_tree(numbered("E=mc^2", "(1)"), width);
        assert_eq!(out(&emitted).text, "E=mc^2    (1)\n", "{width:?}");
    }
    // Where the line can break, the number goes to the next line, at its
    // right edge.
    let emitted = emit_tree(numbered("E = mc^2", "(1)"), Some(12));
    assert_eq!(out(&emitted).text, "E =\nmc^2     (1)\n");
    assert_eq!(construct::FLUSH_RIGHT_GAP, 4);
}

#[test]
fn a_flush_right_node_keeps_the_marks_inside_it() {
    let mut site = PresSite::new(&vocabulary());
    let formula = site.text("x");
    let bold = site.text("(2)");
    let span = site.pres(pres::SPAN, SpanPayload { style: Some(SpanStyle::Bold), ..SpanPayload::default() }, vec![bold]);
    let number = site.pres(FLUSH_RIGHT, FlushRightPayload, vec![span]);
    let par = par_of(&mut site, vec![formula, number]);
    let emitted = emit_tree(site.finish(vec![par]), Some(10));
    let output = out(&emitted);
    assert_eq!(output.text, "x      (2)\n");
    assert_eq!(styled(output, &TextStyle::Bold), ["(2)"]);
    let bold = output.styles.iter().find(|mark| mark.style == TextStyle::Bold).expect("bold");
    assert_eq!(bold.bytes, 7..10);
}

#[test]
fn a_flush_right_node_whose_content_takes_several_lines_is_reported_and_printed_in_place() {
    let mut site = PresSite::new(&vocabulary());
    let before = site.text("x ");
    // Two blocks of a run: they take two lines.
    let first = par(&mut site, "first");
    let second = par(&mut site, "second");
    let number = site.pres(FLUSH_RIGHT, FlushRightPayload, vec![first, second]);
    let par = par_of(&mut site, vec![before, number]);
    let emitted = emit_tree(site.finish(vec![par]), Some(40));
    expect(emitted.diags.iter(), "flm.text.flush-right-lines").data(serde_json::json!({ "lines": 2 })).once();
    let output = emitted.output.as_ref().expect("the emission ran");
    assert_eq!(output.text, "x first\nsecond\n");
}

// --- ruled ---------------------------------------------------------------------------------------

#[test]
fn a_ruled_node_draws_its_rules_as_wide_as_its_widest_line() {
    let mut site = PresSite::new(&vocabulary());
    let title = par(&mut site, "Bounds on approximate codes");
    let node = ruled(&mut site, true, true, vec![title]);
    let emitted = emit_tree(site.finish(vec![node]), Some(20));
    let output = out(&emitted);
    let rule = "=".repeat("approximate codes".len());
    assert_eq!(output.text, format!("{rule}\nBounds on\napproximate codes\n{rule}\n"));
    assert_eq!(styled(output, &TextStyle::Rule), [rule.as_str(), rule.as_str()]);
    assert_eq!(TextStyle::Rule.name(), "rule");
}

#[test]
fn a_ruled_node_draws_only_the_rules_its_payload_asks_for() {
    for (above, below, expected) in [
        (true, false, "=====\nTitle\n"),
        (false, true, "Title\n=====\n"),
        (false, false, "Title\n"),
    ] {
        let mut site = PresSite::new(&vocabulary());
        let title = par(&mut site, "Title");
        let node = ruled(&mut site, above, below, vec![title]);
        let emitted = emit_tree(site.finish(vec![node]), Some(40));
        let output = out(&emitted);
        assert_eq!(output.text, expected, "{above} {below}");
        assert_eq!(styled(output, &TextStyle::Rule).len(), usize::from(above) + usize::from(below));
    }
}

#[test]
fn a_ruled_node_uses_the_character_of_a_root_heading() {
    let mut site = PresSite::new(&vocabulary());
    let title = par(&mut site, "Title");
    let node = ruled(&mut site, true, true, vec![title]);
    let options = TextRenderOptions { heading_rules: HeadingRules::Unicode, ..TextRenderOptions::default() };
    let emitted = emit_trees_under(vec![site.finish(vec![node])], &options);
    assert_eq!(out(&emitted).text, "═════\nTitle\n═════\n");
}

#[test]
fn a_ruled_node_is_a_block_of_its_run() {
    let mut site = PresSite::new(&vocabulary());
    let before = par(&mut site, "Before.");
    let title = par(&mut site, "Title");
    let node = ruled(&mut site, true, true, vec![title]);
    let after = par(&mut site, "After.");
    let emitted = emit_tree(site.finish(vec![before, node, after]), Some(40));
    assert_eq!(out(&emitted).text, "Before.\n\n=====\nTitle\n=====\n\nAfter.\n");
}

#[test]
fn a_ruled_node_whose_body_prints_nothing_prints_nothing() {
    let mut site = PresSite::new(&vocabulary());
    let empty = ruled(&mut site, true, true, Vec::new());
    let after = par(&mut site, "After.");
    let emitted = emit_tree(site.finish(vec![empty, after]), Some(40));
    let output = out(&emitted);
    assert_eq!(output.text, "After.\n");
    assert!(styled(output, &TextStyle::Rule).is_empty());
}
