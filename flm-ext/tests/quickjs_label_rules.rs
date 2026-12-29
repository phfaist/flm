//! A rule for the identities of labels written in JavaScript: an extension
//! whose two stages write the tables `flm.refs.label-identities` and
//! `flm.refs.target-identities`. The check is that of
//! `tests/common/label_rules.rs`, which the rule written in Rust runs too.

#![cfg(feature = "quickjs")]

mod common;

use flm_core::core::settings::PackageSettings;
use flm_ext::quickjs::{JsHost, JsSettings};

/// The extension `wc`. A label of one of the types `LOCAL_TYPES` is local to
/// the source in which it is written: the scope of its identity is the
/// canonical path of the source. In the text of a user definition itself, the
/// identity of a target of these types depends on where the definition is used.
const MAIN: &str = r#"
import { StageDecl, Effect, Scope, Needs } from "flm:core/stage";
import { written_origin } from "flm:lang";
import { REFPOINTS } from "flm:stdlib/features/refpoints";
import { LABEL_IDENTITIES, TARGET_IDENTITIES, site_targets } from "flm:stdlib/features/refs";

const LOCAL_TYPES = ["eq", "sec", "item"];

const is_local = (label) => LOCAL_TYPES.includes(label.ref_type);

function identity(label, origin) {
  return { scope: is_local(label) ? origin.canonical_path : null, label };
}

const identify_labels = {
  decl: () => new StageDecl("wc.identify-labels", Effect.Compute, Scope.PerTree).writes(LABEL_IDENTITIES),
  needs: () => new Needs().reads(REFPOINTS),
  run(cx, out) {
    const { refpoints } = cx.get(REFPOINTS);
    const table = out.table(LABEL_IDENTITIES);
    for (const node of cx.my_tree().root().descendants()) {
      const addr = cx.addr_of(node);
      for (let index = 0, record; (record = refpoints.point({ addr, index })); index++) {
        const { labels } = record.point;
        if (!labels.length) continue;
        const origin = written_origin(node);
        table.push({ point: record.id, identities: labels.map((label) => identity(label, origin)) });
      }
    }
  },
};

const identify_targets = {
  decl: () => new StageDecl("wc.identify-targets", Effect.Compute, Scope.PerTree).writes(TARGET_IDENTITIES),
  needs: () => new Needs(),
  run(cx, out) {
    const table = out.table(TARGET_IDENTITIES);
    for (const node of cx.my_tree().root().descendants()) {
      site_targets(node).forEach((label, index) => {
        const origin = written_origin(node);
        const at_use = origin.is_definition && is_local(label);
        table.push({ site: { addr: cx.addr_of(node), index }, target: at_use ? "at_use" : { identity: identity(label, origin) } });
      });
    }
  },
};

export default function (ext) {
  ext.package("_", { features: { labels: { register(b) {
    b.stage(identify_labels);
    b.stage(identify_targets);
  } } } });
}
"#;

#[test]
fn a_label_of_a_local_type_belongs_to_its_source() {
    let factory = common::js_factory(&JsHost::new(JsSettings::default()), MAIN);
    let package = factory.build(&PackageSettings::new()).expect("the package builds");
    common::label_rules::a_label_of_a_local_type_belongs_to_its_source(package, "wc");
}
