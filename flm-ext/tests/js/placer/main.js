// tests/js/placer/main.js: an assembly stage, `placer.assemble`, and the placing
// command `\placenote[label]` (the element `placer.note`), whose sites the stage
// receives. When a document is made, the stage adds a tree before the author's
// trees, composed of a node of the element `placer.aside`, which no document
// writes and whose one argument holds the nodes parsed from a text; the rule of
// the element writes that argument in a block. The stage places at each use of
// `\placenote` a tree that holds the text of the use's argument (`none` when the
// use gives none). A use whose argument is `fail` makes the handler fail.
//
// The feature also declares the piece `placer.notes`, a tree of the document
// placed after the content: a node of its own element `placer.notes`, a block
// composed from parts, which holds a heading of the kind `backmatter` titled
// "Placed notes", with the label `sec:placed-notes`, and the text "Notes of the
// extension."; the function that builds the node fails unless the tree that
// it composed holds the piece at its top level (`pieces_of_tree`). The command
// `\placenotes` (the element `placer.shownotes`) shows the piece where it
// stands.
//
// The argument orders of the prelude this module uses:
//   new PlacingCommand(element, command, [arg, …]).docs(text)
//   placing_command(b, command)
//   new AssemblyDecl(name).docs(text).placing_command(command)
//   b.assembly_stage({ decl(), assemble(cx, out) })
//   cx.registry().lang()                            → the language
//   parse_fragment(lang, source, origin, layout)    → Fragment
//   out.add(position, fragment), out.place(site, fragment)
//   site.record()                                   → [text or null, …], one per argument
//   new PieceDecl(name, element, place, { build(registry) }, docs)
//   b.peer_slot(SLOT, decl)
//   copy_pieces_into_value(registry, pieces, anchor, content) → Tree
//   heading_node(registry, kind, title, labels)     → UnwrittenPiece
//   SyntaxDef.Unwritten(key, args)
//   new Fragment(tree, layout)
//   new PieceCommand(element, command, [arg, …], { shows(record, registry, piece_use) }).docs(text)
//   piece_command(b, command)
//   piece_use.show(piece, written)
//   pieces_of_tree(registry, tree)                  → [name, …]
import { AssemblyDecl, Position } from "flm:core/assembly";
import { DefaultMark, Lowering, LoweringDecl, LoweringRule } from "flm:core/lowering";
import { PieceDecl, PiecePlace } from "flm:core/piece";
import { parse_fragment } from "flm:lang";
import { ValueContent, copy_pieces_into_value } from "flm:lang/copy";
import { ArgDef, ElementDef, SyntaxDef } from "flm:lang/mint";
import { BlockRole } from "flm:model/aspects";
import { Fragment, FragmentLayout } from "flm:model/doc";
import { Aspect, ElementSpec } from "flm:model/element";
import { PieceCommand, SLOT, piece_command, pieces_of_tree } from "flm:stdlib/backends/pieces";
import { BLOCK } from "flm:stdlib/backends/pres";
import { BACKMATTER, heading_node } from "flm:stdlib/features/headings";
import { PlacingCommand, placing_command } from "flm:stdlib/placing";

// The piece, and its piece element.
const NOTES = "placer.notes";

// The element that no document writes, and the key of its declaration.
const ASIDE = "placer.aside";
const ASIDE_KEY = "aside";

export default function (ext) {
  ext.package("_", {
    features: {
      notes: {
        title: "Placed notes",
        docs: "Adds a tree before the document, a note at each `\\placenote`, and the piece `placer.notes`.",
        register,
      },
    },
  });
}

function register(b) {
  const owner = b.feature();
  placing_command(b, new PlacingCommand("placer.note", "placenote", [ArgDef.optional("label")]).docs("A note placed where the command stands."));
  register_aside(b);
  b.assembly_stage({
    decl: () => new AssemblyDecl("placer.assemble").docs("Adds a tree before the document and a note at each `\\placenote`.").placing_command("placenote"),
    assemble(cx, out) {
      const registry = cx.registry();
      const lang = registry.lang();
      const fragment = (text) => parse_fragment(lang, text, "placer", FragmentLayout.Blocks);
      const root = parse_fragment(lang, "Added before the document.", "placer", FragmentLayout.Inline).tree().root();
      const text = [...root.children()].map((child) => ({ node: child }));
      const aside = { unwritten: { owner, element: ASIDE, key: ASIDE_KEY, arguments: [{ content: text }] } };
      const tree = copy_pieces_into_value(registry, [aside], root, ValueContent.Own);
      out.add(Position.Before, new Fragment(tree, FragmentLayout.Blocks));
      for (const site of cx.sites()) {
        const [label] = site.record();
        if (label === "fail") throw new Error("the label `fail` makes the stage fail");
        out.place(site, fragment(`Note: ${label ?? "none"}.`));
      }
    },
  });
  register_notes(b);
}

// The element `placer.aside`, which no document writes, and its rule, which
// writes its argument in a block.
function register_aside(b) {
  const spec = new ElementSpec(ASIDE).with(Aspect.BlockRoleAspect(BlockRole.Block));
  b.element(new ElementDef(b.feature(), [], SyntaxDef.Unwritten(ASIDE_KEY, [ArgDef.mandatory("text")]), spec));
  const lower = (node, cx, lw) =>
    Lowering.Emit([lw.pres(cx, BLOCK, { role: ASIDE }, lw.lower_nodes(cx, node.argument_content_nodes_named("text")))]);
  b.lowering_rule(new LoweringRule(`${ASIDE}.lower.default`, ASIDE, new LoweringDecl().produces(BLOCK), { lower }, DefaultMark.Everywhere));
}

// The piece `placer.notes`, its element and its rule, and the command that
// shows it.
function register_notes(b) {
  const spec = new ElementSpec(NOTES).with(Aspect.BlockRoleAspect(BlockRole.Block));
  b.element(new ElementDef(b.feature(), [], SyntaxDef.Synthesized, spec));
  const lower = (node, cx, lw) =>
    Lowering.Emit([lw.pres(cx, BLOCK, { role: NOTES }, lw.lower_nodes(cx, [...node.slot_content_nodes_named("body")]))]);
  b.lowering_rule(new LoweringRule(`${NOTES}.lower.default`, NOTES, new LoweringDecl().produces(BLOCK), { lower }, DefaultMark.Everywhere));
  const node = {
    build(registry) {
      const parsed = parse_fragment(registry.lang(), "Notes of the extension.", "placer", FragmentLayout.Inline);
      const root = parsed.tree().root();
      const heading = heading_node(registry, BACKMATTER, [{ text: "Placed notes" }], [{ ref_type: "sec", ref_label: "placed-notes" }]);
      const body = [{ unwritten: heading }, ...[...root.children()].map((child) => ({ node: child }))];
      const tree = copy_pieces_into_value(registry, [{ synthesized: { element: NOTES, slot: "body", body } }], root, ValueContent.Own);
      const held = pieces_of_tree(registry, tree);
      if (held.length !== 1 || held[0] !== NOTES) throw new Error(`the tree holds the pieces [${held}]`);
      return new Fragment(tree, FragmentLayout.Blocks);
    },
  };
  b.peer_slot(SLOT, new PieceDecl(NOTES, NOTES, PiecePlace.AfterContent, node, "The notes of the extension."));
  const shows = {
    shows(record, registry, piece_use) {
      piece_use.show(NOTES, null);
    },
  };
  piece_command(b, new PieceCommand("placer.shownotes", "placenotes", [], shows).docs("Shows the notes of the extension where the command stands."));
}
