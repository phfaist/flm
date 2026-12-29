//! The stub extension of the engine `native`'s proof, written against the guest
//! client `flm_ext::guest`: compiled into the test program of
//! `flm-ext/tests/native.rs`, which includes this file as a module (so it uses no
//! `crate::` path), and built unchanged for `wasm32-unknown-unknown`.
//!
//! Its feature `stub` declares the table `stub.tally`, written by the stage
//! `stub.tally` (one run per tree), which reads the option `stub.tagging`, calls the
//! host service `probe` and pushes one item per tree; and the macro
//! `\stubbox{content}` (the element `stub.box`), whose lowering rule lowers the
//! content and writes it between angle brackets. While the rule lowers its
//! content, [`lowering_content`] answers `true` on the thread: the proof tests
//! read it from the other extension's code, to check that this code runs inside
//! the stub's request.
//!
//! The feature also declares the table `stub.tex`, written by the stage `stub.tex`
//! (one run per tree), which calls the writer of a formula's TeX through the guest
//! client: per math group of the tree its parts (`group_tex`), per display-math
//! environment the parts and the trailing run of each line (`line_tex`, over the
//! content of each line `equation_lines` answers), each hole read back as its
//! command and its node's source.
//!
//! The feature builds the four formula rules of `math-passthrough` through the guest
//! client under names of its own (`stub.math.…`): it registers the two that stage
//! `flm.pres.math-passthrough`, marked never a default, with the peer tables the
//! environment's rule reads, so that the formulas stay `math-passthrough`'s; it builds
//! the two of the recomposed LaTeX without registering them, since their mark is the
//! library's (the default on that backend), which `math-passthrough`'s own rules hold.
//!
//! The package `assembly` declares, in its feature `notes`, the placing command
//! `\placenote[label]` (the element `stub.note`) and the assembly stage `stub.notes`,
//! which receives its sites. When a document is made, the stage adds a tree before the
//! author's trees, composed of a node of the element `stub.aside`, which no document
//! writes and whose one argument holds the nodes parsed from a text; the rule of the
//! element writes that argument in a block. The stage places at each use of
//! `\placenote` a tree that holds the text of the use's argument (`none` when the use
//! gives none); a use whose argument is `fail` makes the handler fail. The feature also
//! declares the piece `stub.endnotes`, a tree of the document placed after the content: a
//! node of its own element `stub.endnotes`, a block composed from parts, which holds a
//! heading of the kind `backmatter` titled "Placed notes", with the label
//! `sec:placed-notes`, and the text "Notes of the extension.". The command
//! `\showendnotes` (the element `stub.showendnotes`) shows the piece where it stands.
//!
//! The package `labels` decides the identities of labels: its stages
//! `stub.identify-labels` and `stub.identify-targets`, which run when a plan request
//! prefers them, make the labels of the types `eq`, `sec` and `item` local to the source in
//! which they are written. The scope of such an identity is the canonical path of the
//! source, and a target of these types in the text of a user definition itself is
//! identified where the definition is used.

use std::cell::Cell;
use std::sync::Arc;

use flm_ext::ExtError;
use flm_ext::adapter::values::JsonForm;
use flm_ext::guest::core::assembly::{AssemblyCx, AssemblyDecl, AssemblyOut, AssemblyStage, Position};
use flm_ext::guest::core::data::store::StageOut;
use flm_ext::guest::core::data::table::TableValue;
use flm_ext::guest::core::lowering::{
    DefaultMark, Lower, LowerCx, Lowerer, Lowering, LoweringDecl, LoweringRule,
};
use flm_ext::guest::core::piece::{BuildPieceNode, PieceDecl, PiecePlace};
use flm_ext::guest::core::registry::{Contributed, FeatureBuilder, FlmRegistry};
use flm_ext::guest::core::run::StageCx;
use flm_ext::guest::core::stage::{Effect, Needs, Scope, Stage, StageDecl};
use flm_ext::guest::host::HostHandle;
use flm_ext::guest::lang::mint::{ArgDef, ElementDef, SyntaxDef};
use flm_ext::guest::lang::copy::{copy_pieces_into_value, ArgumentPieces, SynthesizedPiece, UnwrittenPiece, ValueContent, ValuePiece};
use flm_ext::guest::lang::{parse_fragment, written_origin, FlmOrigin};
use flm_ext::guest::lang::rewrites::userdefs::StagedNodes;
use flm_ext::guest::math_passthrough::{self, latex};
use flm_ext::guest::model::aspects::{BlockRole, FixedBlockRole, Label, PointId};
use flm_ext::guest::model::doc::{Fragment, FragmentLayout};
use flm_ext::guest::model::element::{Aspect, ElementSpec};
use flm_ext::guest::stdlib::backends::pieces::{self, piece_command, PieceCommand, PieceUse, ShowsPieces};
use flm_ext::guest::stdlib::backends::pres::BLOCK;
use flm_ext::guest::stdlib::features::headings::{heading_node, BACKMATTER};
use flm_ext::guest::stdlib::features::math::{self, TexPart};
use flm_ext::guest::stdlib::features::refpoints::REFPOINTS;
use flm_ext::guest::stdlib::features::refs::{
    site_targets, LabelIdentity, SiteId, TargetIdentity, LABEL_IDENTITIES, TARGET_IDENTITIES,
};
use flm_ext::guest::stdlib::placing::{placing_command, PlacingCommand};
use flm_ext::guest::techy::node::{Node, NodeKindName};
use flm_ext::guest::{Extension, Feature, Package};
use serde_json::{Value, json};

/// The table the stage writes.
const TALLY: &str = "stub.tally";

/// The option the stage reads.
const TAGGING: &str = "stub.tagging";

/// The table of the formulas' TeX.
const TEX: &str = "stub.tex";

/// The name of `math-passthrough`'s rule of `flm.math`, registered by the feature.
pub const MATH_RULE: &str = "stub.math.lower";

/// The name of `math-passthrough`'s rule of `flm.math.environment`, registered by the
/// feature.
pub const ENVIRONMENT_RULE: &str = "stub.math.environment.lower";

// The static `FLM_EXTENSION` (on every target) and the module's exports (on `wasm32`).
flm_ext::guest::extension!(extension);

thread_local! {
    /// How many requests `lower_nodes` of the rule of `\stubbox` run on this thread.
    static LOWERING: Cell<u32> = const { Cell::new(0) };
}

/// Whether the rule of `\stubbox` is lowering its content on this thread: whether one of
/// its requests `lower_nodes` runs.
pub fn lowering_content() -> bool {
    LOWERING.with(|running| running.get() > 0)
}

/// The settings the feature declares: the option `stub.tagging`, set by a render.
fn settings() -> Value {
    json!({
        "options": {
            TAGGING: {
                "bind": "render",
                "docs": "How the tally is tagged.",
                "schema": {
                    "type": "object",
                    "properties": { "tag": { "type": "string", "description": "The tag of each item." } },
                },
            },
        },
    })
}

fn extension(ext: &mut Extension) {
    ext.package(
        "_",
        Package::new().host(["probe"]).feature(
            "stub",
            Feature::new().title("Stub").docs("The native engine's stub.").settings(settings()).register(register),
        ),
    );
    ext.package(
        "assembly",
        Package::new().feature(
            "notes",
            Feature::new()
                .title("Placed notes")
                .docs("Adds a tree before the document, a note at each `\\placenote`, and the piece `stub.endnotes`.")
                .register(register_notes),
        ),
    );
    ext.package(
        "labels",
        Package::new().feature("by-source", Feature::new().title("Labels by source").register(register_label_rule)),
    );
}

/// The element of the package `assembly` that no document writes, and the key of its
/// declaration.
const ASIDE: &str = "stub.aside";
const ASIDE_KEY: &str = "aside";

/// The stage of the package `assembly`: a tree before the author's trees, and a note at
/// each use of `\placenote`. It holds the name of the feature that declares `stub.aside`.
struct Notes(String);

impl AssemblyStage for Notes {
    fn decl(&self) -> AssemblyDecl {
        AssemblyDecl::new("stub.notes")
            .docs("Adds a tree before the document and a note at each `\\placenote`.")
            .placing_command("placenote")
    }

    fn assemble(&self, cx: &AssemblyCx, out: &mut AssemblyOut) -> Result<(), ExtError> {
        let registry = cx.registry()?;
        let lang = registry.lang()?;
        let fragment = |text: &str| parse_fragment(&lang, text, "stub", FragmentLayout::Blocks);
        let root = parse_fragment(&lang, "Added before the document.", "stub", FragmentLayout::Inline)?.tree()?.root()?;
        let text = root.children()?.iter().map(|child| child.map(ValuePiece::Node)).collect::<Result<Vec<_>, _>>()?;
        let aside = UnwrittenPiece {
            owner: self.0.clone(),
            element: ASIDE.to_string(),
            key: ASIDE_KEY.to_string(),
            at: None,
            arguments: vec![Some(ArgumentPieces::Content(text))],
        };
        let tree = copy_pieces_into_value(&registry, &[ValuePiece::Unwritten(aside)], &root, ValueContent::Own)?;
        out.add(Position::Before, &Fragment::new(&tree, FragmentLayout::Blocks)?)?;
        for site in cx.sites()?.iter() {
            let site = site?;
            let label = site.record()?.into_iter().next().flatten();
            if label.as_deref() == Some("fail") {
                return Err(ExtError::Handler { detail: "the label `fail` makes the stage fail".to_string(), data: Value::Null });
            }
            out.place(&site, &fragment(&format!("Note: {}.", label.as_deref().unwrap_or("none")))?)?;
        }
        Ok(())
    }
}

/// The piece of the package `assembly`, and its piece element.
const ENDNOTES: &str = "stub.endnotes";

/// The object that builds the node of the piece `stub.endnotes`: a node of its element,
/// composed from the nodes of a parsed text. It fails unless the composed tree holds the
/// piece at its top level (`pieces_of_tree`).
struct EndNotes;

impl BuildPieceNode for EndNotes {
    fn build(&self, registry: &FlmRegistry) -> Result<Fragment, ExtError> {
        let parsed = parse_fragment(&registry.lang()?, "Notes of the extension.", "stub", FragmentLayout::Inline)?;
        let root = parsed.tree()?.root()?;
        let title = vec![ValuePiece::Text("Placed notes".to_string())];
        let heading = heading_node(registry, BACKMATTER, title, &[Label::new("sec", "placed-notes")])?;
        let mut body = vec![ValuePiece::Unwritten(heading)];
        for child in root.children()?.iter() {
            body.push(ValuePiece::Node(child?));
        }
        let notes = SynthesizedPiece { element: ENDNOTES.to_string(), slot: "body".to_string(), at: None, body, payload: None };
        let tree = copy_pieces_into_value(registry, &[ValuePiece::Synthesized(notes)], &root, ValueContent::Own)?;
        let held = pieces::pieces_of_tree(registry, &tree)?;
        if held != [ENDNOTES] {
            return Err(ExtError::Handler { detail: format!("the tree holds the pieces {held:?}"), data: Value::Null });
        }
        Fragment::new(&tree, FragmentLayout::Blocks)
    }
}

/// The body of the rule of `stub.endnotes`: a block of that role, which holds the lowered
/// body.
struct EndNotesBlock;

impl Lower for EndNotesBlock {
    fn lower(&self, node: &Node, cx: &mut LowerCx, lw: &mut Lowerer) -> Result<Lowering, ExtError> {
        let body = lw.lower_nodes(cx, &node.slot_content_nodes_named("body")?)?;
        let mut staged = StagedNodes::default();
        staged.push(lw.pres(cx, BLOCK, &json!({ "role": ENDNOTES }), body)?);
        Ok(Lowering::Emit(staged))
    }
}

/// The body of the rule of `stub.aside`: a block of that role, which holds the lowered
/// argument.
struct AsideBlock;

impl Lower for AsideBlock {
    fn lower(&self, node: &Node, cx: &mut LowerCx, lw: &mut Lowerer) -> Result<Lowering, ExtError> {
        let text = node.argument_content_nodes_named("text")?.unwrap_or_default();
        let content = lw.lower_nodes(cx, &text)?;
        let mut staged = StagedNodes::default();
        staged.push(lw.pres(cx, BLOCK, &json!({ "role": ASIDE }), content)?);
        Ok(Lowering::Emit(staged))
    }
}

/// The object of `\showendnotes`: each use shows the piece `stub.endnotes`.
struct ShowEndNotes;

impl ShowsPieces for ShowEndNotes {
    fn shows(&self, _: Vec<Option<String>>, _: &FlmRegistry, piece_use: &mut PieceUse) -> Result<(), ExtError> {
        piece_use.show(ENDNOTES, None)
    }
}

/// The feature `notes` of the package `assembly`: the placing command `\placenote`, the
/// element `stub.aside` and its rule, and the stage that receives the sites of the
/// command; the piece `stub.endnotes`, its element and its rule, and the command that
/// shows it.
fn register_notes(b: &mut FeatureBuilder, _: &Value) -> Result<(), ExtError> {
    let command = PlacingCommand::new("stub.note", "placenote", vec![ArgDef::optional("label")])
        .docs("A note placed where the command stands.");
    placing_command(b, command)?;
    let owner = b.feature()?;
    let aside = ElementSpec::new(ASIDE).with(Aspect::BlockRoleAspect(FixedBlockRole(BlockRole::Block)))?;
    let syntax = SyntaxDef::Unwritten { key: ASIDE_KEY.to_string(), args: vec![ArgDef::mandatory("text")] };
    b.element(ElementDef::new(&owner, Vec::<String>::new(), syntax, aside))?;
    let decl = LoweringDecl::new().produces(BLOCK);
    b.lowering_rule(LoweringRule::new("stub.aside.lower.default", ASIDE, decl, Arc::new(AsideBlock), DefaultMark::Everywhere)?)?;
    b.assembly_stage(Arc::new(Notes(owner.clone())))?;
    let spec = ElementSpec::new(ENDNOTES).with(Aspect::BlockRoleAspect(FixedBlockRole(BlockRole::Block)))?;
    b.element(ElementDef::new(&owner, Vec::<String>::new(), SyntaxDef::Synthesized, spec))?;
    let decl = LoweringDecl::new().produces(BLOCK);
    b.lowering_rule(LoweringRule::new("stub.endnotes.lower.default", ENDNOTES, decl, Arc::new(EndNotesBlock), DefaultMark::Everywhere)?)?;
    let piece = PieceDecl::tree(ENDNOTES, ENDNOTES, PiecePlace::AfterContent, Arc::new(EndNotes), "The notes of the extension.")?;
    b.peer_slot(pieces::SLOT, Contributed::Piece(piece))?;
    let shows = PieceCommand::new("stub.showendnotes", "showendnotes", Vec::new(), Arc::new(ShowEndNotes))?;
    piece_command(b, shows.docs("Shows the notes of the extension where the command stands.")?)
}

/// The words of `text`: its runs of letters and digits.
fn words(text: &str) -> usize {
    text.split(|c: char| !c.is_alphanumeric()).filter(|word| !word.is_empty()).count()
}

/// The tally of each tree: its words, the option's tag, and what the host service
/// `probe` answers for them.
struct Tally;

impl Stage for Tally {
    fn decl(&self) -> StageDecl {
        StageDecl::new("stub.tally", Effect::Compute, Scope::PerTree).writes(TALLY).docs("tallies the words of the tree")
    }

    fn needs(&self) -> Needs {
        Needs::new().option(TAGGING)
    }

    fn run(&self, cx: &StageCx, out: &mut StageOut) -> Result<(), ExtError> {
        let tag = cx.option(TAGGING)?["tag"].as_str().unwrap_or("untagged").to_string();
        let tree = cx.tree_id()?.unwrap_or_default();
        let mut count = 0;
        if let Some(my_tree) = cx.my_tree()? {
            for node in my_tree.root()?.descendants()?.kinds(&[NodeKindName::Chars])? {
                count += words(&node?.chars()?.unwrap_or_default());
            }
        }
        let HostHandle::Service(probe) = cx.host("probe")? else {
            return Err(ExtError::Handler { detail: "`probe` must be a named service".to_string(), data: Value::Null });
        };
        let answer = probe.call("tally", json!({ "tree": tree, "words": count, "tag": tag }))?;
        out.table(TALLY)?.push(json!({ "tree": tree, "words": count, "tag": tag, "probe": answer }))
    }
}

/// The parts `parts` as data: `{"tex": text}`, or `{"hole": {"command", "source"}}`
/// with the source of the hole's node.
fn parts_value(parts: &[TexPart]) -> Result<Value, ExtError> {
    let mut values = Vec::with_capacity(parts.len());
    for part in parts {
        values.push(match part {
            TexPart::Tex(text) => json!({ "tex": text }),
            TexPart::Hole(hole) => {
                json!({ "hole": { "command": hole.command, "source": hole.node.span_content()? } })
            }
        });
    }
    Ok(Value::Array(values))
}

/// The TeX of each formula of the tree, as the writer answers it: one item per math
/// group (`{"group": parts}`) and one per display-math environment (`{"lines":
/// [{"parts", "trailing"}, …]}`), in the order of the tree.
struct Tex;

impl Stage for Tex {
    fn decl(&self) -> StageDecl {
        StageDecl::new("stub.tex", Effect::Compute, Scope::PerTree).writes(TEX).docs("writes the TeX of the formulas")
    }

    fn needs(&self) -> Needs {
        Needs::new()
    }

    fn run(&self, cx: &StageCx, out: &mut StageOut) -> Result<(), ExtError> {
        let Some(my_tree) = cx.my_tree()? else { return Ok(()) };
        for node in my_tree.root()?.descendants()? {
            let node = node?;
            let element = node.element_name()?;
            if element == math::MATH {
                out.table(TEX)?.push(json!({ "group": parts_value(&math::group_tex(&node)?)? }))?;
            } else if element == math::ENVIRONMENT {
                let mut lines = Vec::new();
                let mut after_line_end = false;
                for line in math::equation_lines(&node)? {
                    let line = math::line_tex(&line.content, after_line_end)?;
                    after_line_end = line.ends_line();
                    lines.push(json!({ "parts": parts_value(&line.parts)?, "trailing": line.trailing }));
                }
                out.table(TEX)?.push(json!({ "lines": lines }))?;
            }
        }
        Ok(())
    }
}

/// The rule's body of `\stubbox`: the lowered content between angle brackets.
struct Boxed;

impl Lower for Boxed {
    fn lower(&self, node: &Node, cx: &mut LowerCx, lw: &mut Lowerer) -> Result<Lowering, ExtError> {
        let content = node.argument_content_nodes_named("content")?.unwrap_or_default();
        let mut staged = StagedNodes::default();
        staged.push(lw.text(cx, "<")?);
        LOWERING.with(|running| running.set(running.get() + 1));
        let lowered = lw.lower_nodes(cx, &content);
        LOWERING.with(|running| running.set(running.get() - 1));
        staged.push_all(&lowered?);
        staged.push(lw.text(cx, ">")?);
        Ok(Lowering::Emit(staged))
    }
}

fn register(b: &mut FeatureBuilder, _settings: &Value) -> Result<(), ExtError> {
    let owner = b.feature()?;
    b.table(TALLY, "the words of each tree, tagged")?;
    b.stage(Arc::new(Tally))?;
    b.table(TEX, "the TeX of the formulas of each tree")?;
    b.stage(Arc::new(Tex))?;
    let syntax = SyntaxDef::Macro { args: vec![ArgDef::mandatory("content")] };
    b.element(ElementDef::new(&owner, ["stubbox"], syntax, ElementSpec::new("stub.box")))?;
    b.lowering_rule(LoweringRule::new(
        "stub.box.lower",
        "stub.box",
        LoweringDecl::new(),
        Arc::new(Boxed),
        DefaultMark::Everywhere,
    )?)?;
    b.peer_table(math::ANCHORS, "the anchors table, which the environment's rule reads")?;
    b.peer_table(math::COUNTERS, "the counter table, which the environment's rule reads")?;
    b.lowering_rule(math_passthrough::math_rule_named(MATH_RULE, DefaultMark::Never)?)?;
    b.lowering_rule(math_passthrough::environment_rule_named(ENVIRONMENT_RULE, DefaultMark::Never)?)?;
    latex::math_rule_named("stub.math.lower.latex")?;
    latex::environment_rule_named("stub.math.environment.lower.latex")?;
    Ok(())
}

// --- the package `labels` ----------------------------------------------------------------------

/// The label types that the rule makes local to a source.
const LOCAL_TYPES: [&str; 3] = ["eq", "sec", "item"];

/// The identity of `label` written in a source of the origin `origin`.
fn identity(label: Label, origin: &FlmOrigin) -> LabelIdentity {
    match &origin.canonical_path {
        Some(path) if LOCAL_TYPES.contains(&label.ref_type.as_str()) => LabelIdentity::scoped(path, label),
        _ => LabelIdentity::from(label),
    }
}

/// The stage for the labels.
struct IdentifyLabels;

impl Stage for IdentifyLabels {
    fn decl(&self) -> StageDecl {
        StageDecl::new("stub.identify-labels", Effect::Compute, Scope::PerTree).writes(LABEL_IDENTITIES)
    }

    fn needs(&self) -> Needs {
        Needs::new().reads(REFPOINTS)
    }

    fn run(&self, cx: &StageCx, out: &mut StageOut) -> Result<(), ExtError> {
        let Some(TableValue::RefPoints(points)) = cx.get(REFPOINTS)? else { return Ok(()) };
        let Some(tree) = cx.my_tree()? else { return Ok(()) };
        for node in tree.root()?.descendants()? {
            let node = node?;
            let Some(addr) = cx.addr_of(&node)? else { continue };
            for index in 0.. {
                let Some(record) = points.point(PointId { addr: addr.clone(), index })? else { break };
                if record.point.labels.is_empty() {
                    continue;
                }
                let origin = written_origin(&node)?;
                let labels = record.point.labels.into_iter();
                let identities: Vec<Value> = labels.map(|label| identity(label, &origin).to_value()).collect();
                out.table(LABEL_IDENTITIES)?.push(json!({ "point": record.id.to_value(), "identities": identities }))?;
            }
        }
        Ok(())
    }
}

/// The stage for the targets.
struct IdentifyTargets;

impl Stage for IdentifyTargets {
    fn decl(&self) -> StageDecl {
        StageDecl::new("stub.identify-targets", Effect::Compute, Scope::PerTree).writes(TARGET_IDENTITIES)
    }

    fn needs(&self) -> Needs {
        Needs::new()
    }

    fn run(&self, cx: &StageCx, out: &mut StageOut) -> Result<(), ExtError> {
        let Some(tree) = cx.my_tree()? else { return Ok(()) };
        for node in tree.root()?.descendants()? {
            let node = node?;
            for (index, label) in (0..).zip(site_targets(&node)?) {
                let Some(addr) = cx.addr_of(&node)? else { continue };
                let origin = written_origin(&node)?;
                let target = if origin.is_definition && LOCAL_TYPES.contains(&label.ref_type.as_str()) {
                    TargetIdentity::AtUse
                } else {
                    TargetIdentity::Identity(identity(label, &origin))
                };
                let site = SiteId { addr, index };
                out.table(TARGET_IDENTITIES)?.push(json!({ "site": site.to_value(), "target": target.to_value() }))?;
            }
        }
        Ok(())
    }
}

fn register_label_rule(b: &mut FeatureBuilder, _: &Value) -> Result<(), ExtError> {
    b.stage(Arc::new(IdentifyLabels))?;
    b.stage(Arc::new(IdentifyTargets))
}
