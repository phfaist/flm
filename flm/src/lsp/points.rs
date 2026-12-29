//! This module finds the reference point that a [place](super::place) refers to or defines, the
//! place where the reference point is defined, and the references to it.
//!
//! A command that refers to labels or terms declares its *reference sites* with the aspect
//! [`Referencing`]. The table [`REF_RESOLUTIONS`] of a build contains the target of each reference
//! site, and the table [`REFPOINTS`] contains the labels of each reference point. These tables cover
//! every command, including the commands of extensions.
//!
//! The function [`point_at`] finds a reference point from three kinds of places: a reference to it,
//! a label defined for it, and the term that it defines. The last two are recognized by the role of
//! the argument ([`DEFINED_LABEL_ARG_ROLE`], [`DEFINED_TERM_ARG_ROLE`]). All three are also found in
//! an argument of a user definition that inserts the argument at such a place ([`frozen_values`]).

use flm_core::core::run::Run;
use flm_core::lang::FlmSpan;
use flm_core::model::addr::NodeAddr;
use flm_core::model::aspects::{Label, PointId, RefPoint, Referencing};
use flm_core::model::element::element_of;
use flm_core::stdlib::features::defterm::DEFINED_TERM_ARG_ROLE;
use flm_core::stdlib::features::refpoints::REFPOINTS;
use flm_core::stdlib::features::refs::{DEFINED_LABEL_ARG_ROLE, REF_RESOLUTIONS, Resolution, SiteId};

use super::place::{Place, WrittenValue, frozen_values, has_role, written_values};

/// Returns the label or the term that the reference at `place` refers to, with what it was resolved
/// to in `run`, the processed document of the place. Returns `None` when there is no reference at
/// the place, or when it was not resolved.
///
/// The reference is one of the reference sites of a command in which the text of the place is a value
/// ([`frozen_values`]): the command written there, or one that a user definition expands to. The first
/// command that has a site for the value gives it, in three steps:
///
/// 1. When the value is the label of a site, it is this site. The value can be an item, the content of
///    an argument, or the value of a key.
/// 2. Otherwise, when the value is the content of an argument of the command itself, not the value
///    of a key, and the command has exactly one site, it is this site. Examples are the text of a
///    term, the title of a proof, and the text shown for a link (`here` in
///    `\hyperref[thm:big]{here}`).
/// 3. Otherwise the command has no site for the value.
pub(super) fn reference_at<'a>(run: &'a Run, place: &Place<'_>) -> Option<(Label, &'a Resolution)> {
    let resolutions = run.table(REF_RESOLUTIONS).ok()??;
    frozen_values(run, place).find_map(|(addr, node, value)| {
        let mut sites = element_of(&node).aspect::<dyn Referencing>()?.sites(&node);
        let index = match sites.iter().position(|site| is_label(&value.text, &site.target)) {
            Some(index) => index,
            None if value.is_own_content && sites.len() == 1 => 0,
            None => return None,
        };
        let resolution = resolutions.site(SiteId { addr, index: u32::try_from(index).ok()? })?;
        Some((sites.swap_remove(index).target, resolution))
    })
}

/// Returns the reference point that `place` names in `run`, the processed document of the place: the
/// point that a reference designates ([`reference_at`]), or else the point that a label is defined for,
/// or that defines a term. The label is the one by which the text there names the point; `None` for a
/// term where it is defined, which is no label as written. Returns `None` when the place names no point
/// of the document.
pub(super) fn point_at(run: &Run, place: &Place<'_>) -> Option<(Option<Label>, PointId)> {
    if let Some((label, resolution)) = reference_at(run, place) {
        let Resolution::Resolved { point, .. } = resolution else { return None };
        return point.map(|point| (Some(label), point));
    }
    frozen_values(run, place).find_map(|(addr, _, WrittenValue { declaration, text, .. })| {
        let declaration = declaration?;
        if has_role(declaration, DEFINED_LABEL_ARG_ROLE) {
            let label = Label::parse(text.content())?;
            let point = point_with_label(run, addr, &label)?;
            return Some((Some(label), point));
        }
        // The point of a term has labels that its element computed from the term.
        let of_term = |point: &RefPoint| point.computed > 0;
        let point = has_role(declaration, DEFINED_TERM_ARG_ROLE).then(|| nearest_point(run, addr, of_term))??;
        Some((None, point))
    })
}

/// Returns the text that defines `point`, a reference point of `run`: where `label`, one of its labels,
/// is written, else the construct that has the point.
pub(super) fn definition_of(run: &Run, label: Option<&Label>, point: PointId) -> Option<FlmSpan> {
    let NodeAddr { tree, node } = point.addr;
    let construct = run.frozen_tree(tree)?.get(node)?;
    let declarations = run.plan().registry().declarations();
    let written = std::iter::once(construct).chain(construct.descendants()).find_map(|node| {
        let label = label?;
        let is_it = |value: &WrittenValue<'_>| {
            let has_role = value.declaration.is_some_and(|declaration| has_role(declaration, DEFINED_LABEL_ARG_ROLE));
            has_role && is_label(&value.text, label)
        };
        let WrittenValue { text, .. } = written_values(declarations, node).into_iter().find(is_it)?;
        // A construct inside this one can define the same label for a point of its own.
        let defined = point_with_label(run, NodeAddr { tree, node: node.id() }, label);
        (defined == Some(point)).then_some(text)
    });
    written.or_else(|| Some(construct.span().clone()))
}

/// Returns the references of `run` to `point`, in document order: for each, the text of its label,
/// else that of the whole command.
pub(super) fn references_to(run: &Run, point: PointId) -> Vec<FlmSpan> {
    let Ok(Some(resolutions)) = run.table(REF_RESOLUTIONS) else { return Vec::new() };
    let declarations = run.plan().registry().declarations();
    let mut references = Vec::new();
    for (addr, node) in run.walk() {
        let element = element_of(&node);
        let Some(referencing) = element.aspect::<dyn Referencing>() else { continue };
        let mut values = written_values(declarations, node);
        for (index, site) in (0..).zip(referencing.sites(&node)) {
            // Two sites with one label are written one after the other.
            let written = values.iter().position(|value| is_label(&value.text, &site.target));
            let written = written.map(|at| values.remove(at).text);
            let resolution = resolutions.site(SiteId { addr, index });
            if matches!(resolution, Some(Resolution::Resolved { point: Some(to), .. }) if *to == point) {
                references.push(written.unwrap_or_else(|| node.span().clone()));
            }
        }
    }
    references
}

/// Whether `text` is the label `label`, as the library reads a label.
fn is_label(text: &FlmSpan, label: &Label) -> bool {
    Label::parse(text.content()).as_ref() == Some(label)
}

/// Returns the reference point that carries the label `label` written in the node at `addr` of the
/// frozen trees of `run`.
fn point_with_label(run: &Run, addr: NodeAddr, label: &Label) -> Option<PointId> {
    nearest_point(run, addr, |point| point.labels.contains(label))
}

/// Returns the first reference point for which `is_it` holds of the node at `addr` of the frozen trees
/// of `run`, or else of the nearest node around it that has one.
fn nearest_point(run: &Run, addr: NodeAddr, is_it: impl Fn(&RefPoint) -> bool) -> Option<PointId> {
    let points = run.table(REFPOINTS).ok()??;
    let node = run.frozen_tree(addr.tree)?.get(addr.node)?;
    std::iter::successors(Some(node), |node| node.parent()).find_map(|node| {
        let addr = NodeAddr { tree: addr.tree, node: node.id() };
        let mut of_node = (0..).map_while(|index| points.point(PointId { addr, index }));
        of_node.find(|record| is_it(&record.point)).map(|record| record.id)
    })
}
