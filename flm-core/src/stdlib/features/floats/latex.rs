//! The lowering rule of the [`floats`](super) feature for the
//! `latex-recomposed` backend, which writes a float as the environment
//! `flmFloat`, or as LaTeX's float environment of its type with the render
//! option `float_hook` off, and the feature's definition piece, which
//! defines that environment.
//!
//! | written | LaTeX |
//! |---|---|
//! | `\begin{figure}\includegraphics{a.png}\caption{A photo}\label{figure:a}\end{figure}` | `\begin{flmFloat}{figure}{NumCap}\flmIncludeGraphics{a.png}\caption{A photo}\flmLabels{\label{ref1}}\end{flmFloat}` |
//! | `\begin{figure}\includegraphics{a.png}\label{figure:b}\end{figure}` | `\begin{flmFloat}{figure}{NumOnly}\flmIncludeGraphics{a.png}\caption{}\flmLabels{\label{ref1}}\end{flmFloat}` |
//! | `\begin{figure}\nonumber\includegraphics{a.png}\caption{A photo}\label{figure:a}\end{figure}` | `\begin{flmFloat}{figure}{CapOnly}\flmIncludeGraphics{a.png}\caption{A photo}\phantomsection\flmLabelsWithDisplayText{A photo}{\flmLabels{\label{ref1}}}\end{flmFloat}` |
//! | `\begin{figure}\includegraphics{a.png}\end{figure}` | `\begin{flmFloat}{figure}{Bare}\flmIncludeGraphics{a.png}\end{flmFloat}` |
//!
//! # The environment and its four cases
//!
//! The rule [`LATEX_RULE`] ([`FloatLatexRule`]) writes a float as
//! `\begin{flmFloat}{<type>}{<case>}`, then the float's content, lowered
//! through the ordinary rules (an image as the `graphics` feature's
//! `\flmIncludeGraphics`), then `\caption{<caption>}` where the float has a
//! caption (the caption's full content; see [A caption that is not
//! movable](#a-caption-that-is-not-movable)), then its labels, then
//! `\end{flmFloat}`. The **case** ([`FloatCase`]) says whether the float is
//! numbered and whether it has a caption: `NumCap`, `NumOnly`, `CapOnly` or
//! `Bare`.
//!
//! Whether the float is numbered is taken from the float type's numbering
//! policy and the float's `\label` and `\nonumber`, as [`read_float`] reads
//! them, and never from the run's counter table: LaTeX numbers the float, so
//! a float that its policy numbers is written as numbered even when the
//! numbering feature is not registered. `\nonumber` is never written, since
//! the case carries it. A `NumOnly` float is written with an empty
//! `\caption{}` before its labels, so that LaTeX shows its number.
//!
//! The labels are written as their safe labels, the keys the recomposed
//! LaTeX writes for FLM labels (`ref1`, `ref2`, …;
//! [`SafeLabels`]), inside the LaTeX hook `\flmLabels`
//! ([`refs::stage_label_group`]). A numbered float's labels follow its
//! caption, so that they refer to its number. A `CapOnly` float has no number
//! for a label to refer to: its labels are written after `\phantomsection`,
//! which places a link target there, inside the LaTeX hook
//! `\flmLabelsWithDisplayText{<shown>}{\flmLabels{…}}`
//! ([`refs::stage_labels_with_display_text`]), so that a reference to the
//! float prints `<shown>`, as on FLM's other outputs. `<shown>` is the
//! caption's alternative text where its optional argument gives one, else the
//! caption as shown again where the caption is not movable ([A caption that is
//! not movable](#a-caption-that-is-not-movable)), else its full content,
//! lowered as ordinary content. With the
//! render option
//! [`label_hooks`](crate::stdlib::backends::latex_recomposed::LatexRecomposedRenderOptions::label_hooks)
//! off, the labels are written as bare `\label` commands, without either
//! LaTeX hook. A `Bare` float's labels are written in `\flmLabels` alone: a
//! reference to it has nothing to show, which FLM's other outputs report.
//!
//! # A caption that is not movable
//!
//! A caption is **not movable** where one of the nodes of its full content is
//! tied to its place ([`tied_nodes`](crate::lang::movable::tied_nodes)), such
//! as an xnote (a note set apart from the running text, such as a footnote,
//! an endnote or a side note; [`xnotes`](crate::stdlib::features::xnotes)).
//! LaTeX sets a caption a second time in the list of figures, and the display
//! text of an unnumbered float a second time at each reference; a note
//! written there would be set again in each place. For such a caption, the
//! rule writes the **caption as shown again** ([`Caption::shown_again`]), the
//! copy that FLM's other outputs show where they show the caption away from
//! the float, in which a note stands as nothing, in these places:
//!
//! - a numbered float's caption is
//!   `\caption[<caption as shown again>]{<caption>}`, with or without the
//!   LaTeX hook, so that the list of figures holds the copy:
//!   `\caption[A photo]{A photo\flmXNfootnote{Taken in 2020.}}`;
//! - the display text of an unnumbered float's labels, where its caption has
//!   no alternative text, is the copy:
//!   `\flmLabelsWithDisplayText{A photo}{…}`. An unnumbered float's caption is
//!   never given an optional argument, which the default definition of
//!   `flmFloat` would set as the caption.
//!
//! The note itself is written once, in the caption. LaTeX sets the mark of a
//! footnote inside a float and loses its text: that is LaTeX's own behavior,
//! and the author's to handle. The alternative text of a caption keeps its
//! meaning, what a reference to an unnumbered float prints, and is never
//! written as the optional argument of a numbered float's caption.
//!
//! Where the copy cannot be made, as for a caption that also holds an element
//! whose copy still states a label (such as a `defterm` environment), the rule
//! fails (`flm.lowering.rule-failed`, at the float) and the float is not
//! written, as for a heading's title ([When a rule
//! fails](crate::guide::rendering#when-a-rule-fails) in the rendering guide).
//!
//! # The definition piece and its LaTeX hooks
//!
//! A definition piece ([`LatexPreambleDef`]) is a unit of LaTeX definitions
//! that a feature registers under an identifier `flm.latex.def.<name>`; a
//! lowering rule requires it by identifier, and the style file holds the text
//! of every piece the document requires. A LaTeX hook is a macro or an
//! environment that the recomposed LaTeX writes and the style file defines
//! with a plain default, which a user redefines in the document's preamble
//! ([LaTeX hooks](crate::stdlib::backends::latex::preamble); [the LaTeX
//! hooks](crate::guide::rendering#the-latex-hooks) in the rendering guide).
//!
//! The feature's definition piece, [`PIECE`] (`flm.latex.def.floats`,
//! [`definition_piece`]), defines the environment `flmFloat` with
//! `\ProvideDocumentEnvironment{flmFloat}{m m}`. The environment calls
//! `\flmFloatSetUseConfig<case>{<type>}{<placement>}` to choose how a float of
//! that case is set, `<placement>` being the value of
//! `\flmFloatPlacementArgs<case>`, then begins the content with
//! `\flmFloatPreamble`. By default, a numbered float is set in the LaTeX
//! float environment that `flmFloat` is given as `<type>` (the type's name,
//! starred under [Wide floats](#wide-floats)) at its placement, `[tbph]`, which lets
//! LaTeX move it; an unnumbered float is set where it is written, in a `center` environment in
//! which `\caption` works as in a float of the type, and a `CapOnly` float's
//! caption is set without a number, as `\caption*` of the `caption` package,
//! which the piece requests ([`packages::CAPTION`]; [package
//! requests](crate::stdlib::backends::latex::packages)). Each of the four
//! commands `\flmFloatSetUseConfig<case>` is a LaTeX hook: redefine it,
//! before or after loading the style file, to set floats differently.
//!
//! The five other LaTeX hooks take their defaults from the render options
//! ([`LatexRecomposedRenderOptions`]): `\flmFloatPlacementArgs<case>`, for
//! each case, is `[<float_placement>]`, empty where
//! [`float_placement`](LatexRecomposedRenderOptions::float_placement) is
//! empty, and `\flmFloatPreamble` is
//! [`float_preamble`](LatexRecomposedRenderOptions::float_preamble),
//! `\centering` by default. The piece's fixed text does not define them: the
//! rule stages their defaults as one definition construct of kind
//! [`LatexDefinitionKind::Declaration`], guarded on the control sequence
//! `\flm@float@defaults` ([`DEFAULTS_GUARD`]), which it defines, each default
//! made with `\providecommand`, so that a definition made before the style
//! file is loaded takes precedence. One placement applies to the four cases;
//! the default definitions of the two unnumbered cases set the float where
//! it is written and do not read it.
//!
//! # Without the LaTeX hook
//!
//! With the render option
//! [`float_hook`](LatexRecomposedRenderOptions::float_hook) off, the rule
//! writes the LaTeX that the hook's default definition runs, and requires
//! neither the definition piece nor the defaults of its hooks:
//!
//! ```latex
//! \begin{figure}[tbph]
//! \centering
//! \flmIncludeGraphics{a.png}\caption{A photo}\flmLabels{\label{ref1}}\end{figure}
//! ```
//!
//! The content and the labels follow their own render options
//! ([`image_hook`](LatexRecomposedRenderOptions::image_hook) for an image,
//! `label_hooks` for the labels).
//!
//! The environment is the float type's name, starred where the content is
//! shown wider than `float_starred_past_width` ([Wide
//! floats](#wide-floats)). Its optional argument is
//! `float_placement`, left out where that is empty, and `float_preamble`
//! follows on a line of its own, where it is not empty. Where both are
//! empty, the content begins with `\relax` ([`CONTENT_GUARD_COMMAND`]),
//! `\begin{figure}\relax`, so that content beginning with `[` is not read
//! as the placement. The caption is
//! `\caption{<caption>}` for a numbered float (with the caption as shown
//! again as its optional argument where the caption is not movable),
//! `\caption{}` for a numbered float without one, `\caption*{<caption>}`
//! for an unnumbered float with a caption, for which the rule requests the
//! `caption` package, and nothing for an unnumbered float without one. The
//! labels are written as with the hook, `\phantomsection` and the display
//! text included, in the form that `label_hooks` selects. Every float is then
//! a LaTeX float, including an unnumbered one, which the default hook sets
//! where it is written.
//!
//! # Wide floats
//!
//! Where the render option
//! [`float_starred_past_width`](LatexRecomposedRenderOptions::float_starred_past_width)
//! is set and the float's content is shown wider than it, the float is
//! written in the starred environment of its type ([`STARRED_SUFFIX`]),
//! which LaTeX sets across both columns of a two-column page:
//! `\begin{figure*}[tbph]` … `\end{figure*}` without the hook, and
//! `\begin{flmFloat}{figure*}{NumCap}` with it. The first argument of
//! `flmFloat` is thus the LaTeX float environment: the default definitions of
//! the numbered cases set the float in it as given, and those of the
//! unnumbered cases, which set the float where it is written, use the type
//! without the star. The width at which the content is shown is a content
//! property ([`ContentProperties`](super::content::ContentProperties)) that
//! the content handler that accepted the content gives, such as the
//! `graphics` feature's handler for an image; a float whose content has no
//! known shown width is not starred. A starred float's reference type,
//! counter and words are those of its type.
//!
//! # The reference type of each float type
//!
//! The recomposed LaTeX writes a reference through the LaTeX hook `\flmRef`,
//! whose default is `\zcref` of the `zref-clever` package, which finds a
//! target's words by its reference type. For each float type that the
//! document uses, the rule writes a declaration of the type's words as that
//! reference type
//! (`\zcRefTypeSetup{figure}{Name-sg={Figure},name-sg={Fig.},Name-pl={Figures},name-pl={Figs.}}`),
//! mapped as for every reference type of the LaTeX family
//! ([`refs::reference_type_words`]): the variant `capital` where the type's
//! words declare it (the base words otherwise) as the capitalized keys, which
//! `\ref[S]` and `\ref[capital]` print; the variant `lowercase` where
//! declared (the base words otherwise) as the lowercase keys, which a
//! reference prints by default; and the variant `abbreviated`, where
//! declared, as the abbreviated keys. Each word is written without the tie
//! that joins it to a number on FLM's own outputs, since `zref-clever` puts
//! its own space between a name and a number. The rule stages this
//! declaration as a definition construct of kind
//! [`LatexDefinitionKind::Declaration`], which the style file holds once per
//! float type, guarded on the control sequence `\flm@float@reftype@<type>`,
//! which it defines. An author
//! who wants other words calls `\zcRefTypeSetup` after loading the style
//! file. The words of every float type are compiled as FLM content once, when
//! the registry is built; a word that does not compile fails the build.
//!
//! The declaration is written only where references are `zref-clever`'s
//! ([`references_are_zref_clever`](LatexRecomposedRenderOptions::references_are_zref_clever)):
//! with the label hooks off and a reference command of the user's
//! ([`ref_nohook_command`](LatexRecomposedRenderOptions::ref_nohook_command)),
//! no reference type is declared, the package is not requested, and the
//! names that the user's package prints are the user's.
//!
//! # A float type that a host configures
//!
//! `figure` and `table` are LaTeX's own environments. The environment of a
//! float type that a host configures (`diagram`) is written by the type's
//! name, and the author's LaTeX must define it as a float environment with a
//! counter of the type's name, for instance through the `newfloat` package,
//! as for a configured list kind or quotation environment; the style file
//! declares none.
//!
//! The rule reads the float through [`read_float`], as every rule lowering a
//! float does, so the recomposed LaTeX reports the same problems as the other
//! backends. The rendering guide shows the result ([floats in the recomposed
//! LaTeX](crate::guide::rendering#floats-in-the-recomposed-latex)).

use std::cmp::Ordering;
use std::collections::BTreeMap;
use std::sync::{Arc, OnceLock};

use techy::core::node::{BuildId, NodeRef, NodeTree};

use crate::core::lowering::{
    DefaultMark, Lower, LowerCx, LowerError, Lowerer, Lowering, LoweringDecl, LoweringRule,
};
use crate::core::registry::{BuildError, FeatureBuilder, Finalizer, LateInit, LateInitError};
use crate::lang::rewrites::userdefs::template::{PlaceholderVocabulary, TemplateLanguage};
use crate::lang::{BuiltLang, Flm, FlmDiagnostics};
use crate::model::element::element_value;
use crate::model::names::{ElementName, Name};
use crate::stdlib::backends::latex::construct::{ARG_SLOT, DEFINITION, ENVIRONMENT, MACRO, RAW};
use crate::stdlib::backends::latex::{
    LatexArgShape, LatexDefinitionKind, LatexDefinitionPayload, LatexEnvironmentPayload,
    LatexMacroPayload, LatexPreambleDef, LatexRawPayload, packages, preamble,
};
use crate::stdlib::backends::latex_recomposed::{
    BACKEND, FloatPlacement, LatexRecomposedRenderOptions, LatexText,
};
use crate::stdlib::backends::lowering::{lower_run, lower_written_pieces};
use crate::stdlib::backends::pres::{BODY_SLOT, PhysicalLength};
use crate::stdlib::features::numbering::{COUNTERS, compile_text, instantiate_fixed};
use crate::stdlib::features::refs::{self, ANCHORS, SAFE_LABELS, SafeLabels};

use super::body::{Caption, is_float_field, label_uses, read_float};
use super::config::FloatType;
use super::content::{ContentPropertiesReads, FloatContentHandler, Handlers};
use super::elements::{FloatElement, float_point};
use super::{
    CAPTION_FIELD, CAPTION_TEXT_ARG, CHECK_HANDLERS, CONTENT_SLOT, FEATURE, FLOAT, TYPES_SLOT,
};

/// The name of the float's rule on the `latex-recomposed` backend,
/// `flm.floats.float.lower.latex-recomposed`, whose body is
/// [`FloatLatexRule`].
pub const LATEX_RULE: &str = "flm.floats.float.lower.latex-recomposed";

/// The name of the feature's definition piece, `floats`; its identifier is
/// `flm.latex.def.floats` ([`PIECE`]).
pub const PIECE_NAME: &str = "floats";

/// The identifier of the feature's definition piece, `flm.latex.def.floats`
/// ([`definition_piece`]).
pub const PIECE: &str = "flm.latex.def.floats";

/// The name of the environment a float is written as, `flmFloat`, a LaTeX
/// hook that the feature's definition piece defines.
pub const ENVIRONMENT_NAME: &str = "flmFloat";

/// The prefix of the names of the four commands that choose how a float of
/// one case is set, `flmFloatSetUseConfig`: `\flmFloatSetUseConfigNumCap` and
/// the three others, one per [`FloatCase`].
pub const SET_USE_CONFIG_PREFIX: &str = "flmFloatSetUseConfig";

/// The prefix of the names of the four commands that hold the placement of a
/// float of one case, `flmFloatPlacementArgs`:
/// `\flmFloatPlacementArgsNumCap` and the three others, one per
/// [`FloatCase`].
pub const PLACEMENT_ARGS_PREFIX: &str = "flmFloatPlacementArgs";

/// The prefix of the control sequence on which the declaration of a float
/// type's reference type is guarded, `flm@float@reftype@`, followed by the
/// type's name.
pub const REFERENCE_TYPE_GUARD_PREFIX: &str = "flm@float@reftype@";

/// The name of the LaTeX hook that begins the content of every float,
/// `flmFloatPreamble`; its default is the render option
/// [`float_preamble`](LatexRecomposedRenderOptions::float_preamble).
pub const PREAMBLE_COMMAND: &str = "flmFloatPreamble";

/// What follows a float type's name in the name of its starred environment,
/// `*`: `figure*`, which LaTeX sets across both columns of a two-column page.
pub const STARRED_SUFFIX: &str = "*";

/// The command written first in a float's content, without the LaTeX hook,
/// where neither a placement nor a preamble follows the beginning of the
/// float environment, `relax`: `\begin{figure}\relax`. It does nothing, and
/// it keeps content that begins with `[` from being read as the
/// environment's optional argument, the placement.
pub const CONTENT_GUARD_COMMAND: &str = "relax";

/// The control sequence on which the declaration of the defaults of the
/// LaTeX hooks `\flmFloatPlacementArgs<case>` and `\flmFloatPreamble` is
/// guarded, `flm@float@defaults`.
pub const DEFAULTS_GUARD: &str = "flm@float@defaults";

/// How a float is written on the recomposed LaTeX: whether it is numbered,
/// under its type's numbering policy and its `\label` and `\nonumber`, and
/// whether it has a caption. The case's name is the second argument of the
/// environment `flmFloat`: `\begin{flmFloat}{figure}{NumCap}`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum FloatCase {
    /// Numbered, with a caption: `Figure 1: A photo`.
    NumCap,
    /// Numbered, without a caption: `Figure 1`, written with an empty
    /// `\caption{}`.
    NumOnly,
    /// A caption and no number: `A photo`.
    CapOnly,
    /// Neither a number nor a caption.
    Bare,
}

impl FloatCase {
    /// The four cases, in the order in which the definition piece defines
    /// their commands.
    pub const ALL: [FloatCase; 4] =
        [FloatCase::NumCap, FloatCase::NumOnly, FloatCase::CapOnly, FloatCase::Bare];

    /// Returns the case of a float, given whether it is numbered and whether
    /// it has a caption.
    pub fn of(numbered: bool, captioned: bool) -> FloatCase {
        match (numbered, captioned) {
            (true, true) => FloatCase::NumCap,
            (true, false) => FloatCase::NumOnly,
            (false, true) => FloatCase::CapOnly,
            (false, false) => FloatCase::Bare,
        }
    }

    /// Returns the case's name, as the environment's argument and the names
    /// of the case's two commands write it: `NumCap`, `NumOnly`, `CapOnly`,
    /// `Bare`.
    pub fn as_str(self) -> &'static str {
        match self {
            FloatCase::NumCap => "NumCap",
            FloatCase::NumOnly => "NumOnly",
            FloatCase::CapOnly => "CapOnly",
            FloatCase::Bare => "Bare",
        }
    }

    /// Returns whether a float of the case is numbered.
    pub fn is_numbered(self) -> bool {
        matches!(self, FloatCase::NumCap | FloatCase::NumOnly)
    }
}

/// Returns the feature's definition piece, `flm.latex.def.floats`, which
/// defines the environment `flmFloat` and the four LaTeX hooks
/// `\flmFloatSetUseConfig<case>` it calls, one per case. The environment also
/// reads `\flmFloatPlacementArgs<case>` and runs `\flmFloatPreamble`, whose
/// defaults the float's rule declares. It requests the `caption` package
/// ([`packages::CAPTION`]) for `\caption*`. See the [module
/// documentation](self#the-definition-piece-and-its-latex-hooks).
pub fn definition_piece() -> LatexPreambleDef {
    LatexPreambleDef::new(
        PIECE_NAME,
        "\
% Floats: a float of FLM's figure, table or a configured float type is
% written as \\begin{flmFloat}{<type>}{<case>} <content> \\caption{<caption>}
% <labels> \\end{flmFloat}, <case> being NumCap (numbered, with a caption),
% NumOnly (numbered, no caption: an empty \\caption{} shows the number),
% CapOnly (a caption, no number) or Bare (neither). <type> is the LaTeX float
% environment: the type's name, with a star (figure*) for a float set
% across both columns of a two-column page.
% \\flmFloatSetUseConfig<case>{<type>}{<placement>}: how a float of the case is
%   set. By default a numbered float is set in the environment <type> at
%   <placement>, and an unnumbered one where it is written, in a center
%   environment in which \\caption works as in the float <type> without its
%   star; a CapOnly float's caption is set with no number (\\caption* of the
%   caption package).
% \\flmFloatPlacementArgs<case>: the placement of a float of the case, and
% \\flmFloatPreamble: the LaTeX that begins the content of every float. Their
%   defaults are declared further down, from the render options of the
%   recomposed LaTeX (by default [tbph] for every case, and \\centering).
% Redefine these commands to set floats differently.
\\def\\flm@float@infloat#1#2{\\edef\\flm@float@begin{\\noexpand\\begin{#1}#2}\\def\\flm@float@end{\\end{#1}}}
\\def\\flm@float@unstarred#1*#2\\@nil{#1}
\\def\\flm@float@incenter#1{\\edef\\flm@float@begin{\\noexpand\\begin{center}\\def\\noexpand\\@captype{\\flm@float@unstarred#1*\\@nil}}\\def\\flm@float@end{\\end{center}}}
\\def\\flm@float@starcaption{\\let\\flm@float@caption\\caption\\def\\caption{\\flm@float@caption*}}
\\ProvideDocumentCommand\\flmFloatSetUseConfigNumCap{m m}{\\flm@float@infloat{#1}{#2}}
\\ProvideDocumentCommand\\flmFloatSetUseConfigNumOnly{m m}{\\flm@float@infloat{#1}{#2}}
\\ProvideDocumentCommand\\flmFloatSetUseConfigCapOnly{m m}{\\flm@float@incenter{#1}\\flm@float@starcaption}
\\ProvideDocumentCommand\\flmFloatSetUseConfigBare{m m}{\\flm@float@incenter{#1}}
\\ProvideDocumentEnvironment{flmFloat}{m m}{%
  \\edef\\flm@float@placement{\\csname flmFloatPlacementArgs#2\\endcsname}%
  \\csname flmFloatSetUseConfig#2\\endcsname{#1}{\\flm@float@placement}%
  \\flm@float@begin\\flmFloatPreamble}{\\flm@float@end}
",
        "`\\begin{flmFloat}{type}{case}`: the LaTeX hook environment of a float, with \
         `\\flmFloatSetUseConfig<case>` for each of its four cases, running `\\flmFloatPreamble` \
         and reading `\\flmFloatPlacementArgs<case>`, whose defaults the float's rule declares",
    )
    .requires([packages::CAPTION])
}

/// The words of one float type's reference type in `zref-clever`, compiled
/// as FLM content: the capitalized singular and plural, the lowercase
/// singular and plural, and the abbreviated ones where the type's words
/// declare them.
struct ReferenceWords {
    /// The keys `Name-sg`, `name-sg`, `Name-pl`, `name-pl`, then the four
    /// abbreviated keys where declared, each with its word.
    keys: Vec<(&'static str, Arc<NodeTree<Flm>>)>,
}

/// The compiled words of every float type of the registry, by type name,
/// filled once the language is built ([`CompileWords`]).
#[derive(Default)]
pub(super) struct TypeWords {
    by_type: OnceLock<BTreeMap<Name, ReferenceWords>>,
}

impl std::fmt::Debug for TypeWords {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let names: Vec<&Name> = self.by_type.get().map(|by| by.keys().collect()).unwrap_or_default();
        f.debug_struct("TypeWords").field("by_type", &names).finish()
    }
}

/// Compiles the word `text` of the float type `name` as FLM content without
/// placeholders.
fn compile_word(
    name: &Name,
    text: &str,
    lang: &BuiltLang,
    language: &TemplateLanguage,
) -> Result<Arc<NodeTree<Flm>>, LateInitError> {
    let what = format!("the words of the float type `{name}`");
    let refused = |detail: String| {
        LateInitError::new(format!(
            "the word `{text}` of the float type `{name}` is not valid FLM text: {detail}"
        ))
    };
    let template = compile_text(text, &what, &PlaceholderVocabulary::new(0), lang, language)
        .map_err(|error| refused(error.to_string()))?;
    instantiate_fixed(&template).map_err(refused)
}

/// Returns the compiled words of `float_type`, under the keys of its
/// reference type ([`refs::reference_type_words`]).
fn reference_words(
    float_type: &FloatType,
    lang: &BuiltLang,
    language: &TemplateLanguage,
) -> Result<ReferenceWords, LateInitError> {
    let mut keys = Vec::new();
    for (key, text) in refs::reference_type_words(&float_type.words) {
        keys.push((key, compile_word(&float_type.name, text, lang, language)?));
    }
    Ok(ReferenceWords { keys })
}

/// The build hook (a [`Finalizer`]) that declares the rule [`LATEX_RULE`]
/// once the service slots are assembled. It hands every float type of the
/// service slot [`TYPES_SLOT`], the feature's own and those other features
/// contribute, to the late-initialization hook that compiles their words once
/// the language is built ([`CompileWords`]), and declares the rule with the
/// reads of every content handler of the service slot [`CONTENT_SLOT`]
/// merged into its declaration ([`latex_rule`]).
struct DeclareRule {
    handlers: Arc<Handlers>,
    words: Arc<TypeWords>,
}

impl Finalizer for DeclareRule {
    fn finalize(&self, b: &mut FeatureBuilder<'_>) -> Result<(), BuildError> {
        let Some(services) = b.services() else {
            return Err(BuildError::Feature {
                feature: b.feature().clone(),
                detail: String::from("the service slots must be assembled before the finalizer runs"),
            });
        };
        let types: Vec<FloatType> = services.services_named::<FloatType>(TYPES_SLOT).cloned().collect();
        let reads: Vec<ContentPropertiesReads> = services
            .shared_named::<dyn FloatContentHandler>(CONTENT_SLOT)
            .map(|handler| handler.content_properties_reads())
            .collect();
        b.late_init(Arc::new(CompileWords { words: Arc::clone(&self.words), types }))?;
        b.lowering_rule(latex_rule(Arc::clone(&self.handlers), Arc::clone(&self.words), &reads))
    }
}

/// The build hook (a [`LateInit`]) that compiles the words of every float
/// type as FLM content, once the language is built. A word that does not
/// compile fails the registry build: the words are configuration, so the
/// problem is reported once rather than at every float.
struct CompileWords {
    words: Arc<TypeWords>,
    types: Vec<FloatType>,
}

impl LateInit for CompileWords {
    fn late_init(&self, lang: &BuiltLang, _diags: &mut FlmDiagnostics) -> Result<(), LateInitError> {
        let language = TemplateLanguage::new(lang).map_err(|errors| {
            LateInitError::new(format!(
                "the template language of the floats feature: {}",
                errors.iter().map(ToString::to_string).collect::<Vec<_>>().join("; ")
            ))
        })?;
        let mut by_type = BTreeMap::new();
        for float_type in &self.types {
            by_type.insert(float_type.name.clone(), reference_words(float_type, lang, &language)?);
        }
        // The hook runs once per registration of the feature, and a registry
        // holds the feature once, so the cell is empty here.
        let _ = self.words.by_type.set(by_type);
        Ok(())
    }
}

/// The body of [`LATEX_RULE`]: it stages the declarations that go to the
/// style file (the defaults of the hooks that the render options set, with
/// the hook, and the float type's reference type), then the environment
/// `flmFloat` with the float's LaTeX float environment and case as
/// arguments, or without the hook that LaTeX float environment itself, around
/// its content, its caption and its labels. The LaTeX float environment is
/// the type's, starred where the content is shown wider than the render
/// option `float_starred_past_width`. Where the caption is not movable, it
/// writes the caption as shown again as the optional argument of a numbered
/// float's caption and as the display text of an unnumbered float's labels
/// where the caption has no alternative text; where that copy cannot be made,
/// the rule fails and the float is not written. See the [module
/// documentation](self).
#[derive(Debug)]
pub struct FloatLatexRule {
    handlers: Arc<Handlers>,
    words: Arc<TypeWords>,
}

/// Stages a raw node (`flm.pres.latex.raw`) holding the LaTeX `text`.
fn raw(cx: &mut LowerCx<'_>, lw: &mut dyn Lowerer, text: &str) -> Result<BuildId, LowerError> {
    lw.pres_with(cx, &ElementName::from(RAW), LatexRawPayload::new(text), Vec::new())
}

/// Stages a call of the macro `\<name>` with arguments of the shapes
/// `shapes`, the content of each argument given in order in `slots`.
fn command(
    cx: &mut LowerCx<'_>,
    lw: &mut dyn Lowerer,
    name: &str,
    shapes: Vec<LatexArgShape>,
    slots: Vec<Vec<BuildId>>,
) -> Result<BuildId, LowerError> {
    lw.pres_slots_with(
        cx,
        &ElementName::from(MACRO),
        LatexMacroPayload::new(name, shapes),
        slots.into_iter().map(|slot| (String::from(ARG_SLOT), slot)).collect(),
    )
}

/// Lowers what a reference to an unnumbered float with a caption prints: the
/// caption's alternative text where its optional argument gives one, as the
/// author wrote it; else the caption as shown again
/// ([`Caption::shown_again`]) where the caption is not movable; else its full
/// content, as the author wrote it.
fn shown(
    cx: &mut LowerCx<'_>,
    lw: &mut dyn Lowerer,
    caption: &Caption<'_>,
) -> Result<Vec<BuildId>, LowerError> {
    if let Some(alt) = &caption.alt {
        return lower_written_pieces(cx, lw, alt);
    }
    if !caption.is_movable() {
        return lw.splice(cx, &caption.shown_again()?);
    }
    lw.lower_arg_named(cx, &caption.node, CAPTION_TEXT_ARG)
}

impl FloatLatexRule {
    /// Stages the declaration of the reference type of `float_type` for the
    /// style file: `\zcRefTypeSetup{<type>}{<keys>}`, guarded on
    /// `\flm@float@reftype@<type>`, which it defines. The rule calls it only
    /// where references are `zref-clever`'s
    /// ([`references_are_zref_clever`](LatexRecomposedRenderOptions::references_are_zref_clever)).
    fn reference_type(
        &self,
        float_type: &FloatType,
        cx: &mut LowerCx<'_>,
        lw: &mut dyn Lowerer,
    ) -> Result<BuildId, LowerError> {
        let name = float_type.name.as_str();
        let words = self
            .words
            .by_type
            .get()
            .and_then(|by| by.get(&float_type.name))
            .ok_or_else(|| LowerError::other(format!("the words of the float type `{name}` were not compiled")))?;
        let mut body = refs::stage_reference_type_setup(cx, lw, name, &words.keys)?;
        let guard = format!("{REFERENCE_TYPE_GUARD_PREFIX}{name}");
        body.push(raw(cx, lw, &format!("\\def\\{guard}{{}}"))?);
        let payload =
            LatexDefinitionPayload::new(LatexDefinitionKind::Declaration, &guard, 0).of_feature(FEATURE);
        lw.pres_slots_with(cx, &ElementName::from(DEFINITION), payload, vec![(String::from(BODY_SLOT), body)])
    }
}

/// Stages the declaration of the defaults of the five LaTeX hooks that the
/// render options set, for the style file: `\providecommand` of
/// `\flmFloatPlacementArgs<case>` for each case, as `[<float_placement>]`
/// (empty where the placement is empty), and of `\flmFloatPreamble`, as
/// `float_preamble`, guarded on `\flm@float@defaults`, which it defines.
fn stage_hook_defaults(
    cx: &mut LowerCx<'_>,
    lw: &mut dyn Lowerer,
    placement: &FloatPlacement,
    preamble: &LatexText,
) -> Result<BuildId, LowerError> {
    let placement = if placement.is_empty() { String::new() } else { format!("[{}]", placement.as_str()) };
    let mut text = String::new();
    for case in FloatCase::ALL {
        text.push_str(&format!("\\providecommand\\{PLACEMENT_ARGS_PREFIX}{}{{{placement}}}", case.as_str()));
    }
    text.push_str(&format!("\\providecommand\\{PREAMBLE_COMMAND}{{"));
    let body = vec![
        raw(cx, lw, &text)?,
        lw.pres_with(cx, &ElementName::from(RAW), preamble.raw_payload(), Vec::new())?,
        raw(cx, lw, &format!("}}\\def\\{DEFAULTS_GUARD}{{}}"))?,
    ];
    let payload =
        LatexDefinitionPayload::new(LatexDefinitionKind::Declaration, DEFAULTS_GUARD, 0).of_feature(FEATURE);
    lw.pres_slots_with(cx, &ElementName::from(DEFINITION), payload, vec![(String::from(BODY_SLOT), body)])
}

/// Whether a float is written in the starred environment of its type: the
/// render option
/// [`float_starred_past_width`](LatexRecomposedRenderOptions::float_starred_past_width)
/// is set and the float's content has a shown width greater than it.
fn is_starred(past_width: Option<PhysicalLength>, shown_width: Option<PhysicalLength>) -> bool {
    match (past_width, shown_width) {
        (Some(past_width), Some(shown_width)) => shown_width.cmp_size(&past_width) == Ordering::Greater,
        _ => false,
    }
}

impl Lower for FloatLatexRule {
    fn lower(
        &self,
        node: NodeRef<'_, Flm>,
        cx: &mut LowerCx<'_>,
        lw: &mut dyn Lowerer,
    ) -> Result<Lowering, LowerError> {
        let reading = read_float(&node, &self.handlers, lw)?;
        let fields = &reading.fields;
        // What the handler that accepted the content knows of it, asked for
        // every float, whatever it is written as.
        let properties = self.handlers.content_properties(&reading.verdict, &fields.body.content, &*lw)?;
        let float_type = &element_value::<FloatElement>(&node)
            .ok_or_else(|| LowerError::structure("a float without its value"))?
            .float_type;
        // The policy's answer, never the counter table's: LaTeX numbers the
        // float.
        let case = FloatCase::of(fields.numbered, fields.caption.is_some());
        let options = lw.option::<LatexRecomposedRenderOptions>()?;
        let (hook, label_hooks) = (options.float_hook, options.label_hooks);
        let zref_clever = options.references_are_zref_clever();
        let (placement, preamble) = (options.float_placement.clone(), options.float_preamble.clone());
        let starred = is_starred(options.float_starred_past_width, properties.shown_width);
        // The LaTeX float environment; the type's own name everywhere else.
        let environment_name = if starred {
            format!("{}{STARRED_SUFFIX}", float_type.name.as_str())
        } else {
            String::from(float_type.name.as_str())
        };
        let mut emitted = Vec::new();
        if hook {
            lw.require(&Name::from(PIECE));
            emitted.push(stage_hook_defaults(cx, lw, &placement, &preamble)?);
        }
        // The reference type, for `zref-clever` alone.
        if zref_clever {
            emitted.push(self.reference_type(float_type, cx, lw)?);
        }
        let mut content = Vec::new();
        if !hook && !preamble.is_empty() {
            // The preamble on a line of its own.
            content.push(raw(cx, lw, "\n")?);
            content.push(lw.pres_with(cx, &ElementName::from(RAW), preamble.raw_payload(), Vec::new())?);
            content.push(raw(cx, lw, "\n")?);
        } else if !hook && placement.is_empty() {
            // Nothing between `\begin{<type>}` and the content: LaTeX would
            // read content beginning with `[` as the placement.
            content.push(command(cx, lw, CONTENT_GUARD_COMMAND, Vec::new(), Vec::new())?);
        }
        // The body as written, the fields left out: on the raw tree this
        // backend reads, the fields stand among the body's children.
        let body: Vec<NodeRef<'_, Flm>> = node.body().map(|body| body.iter().collect()).unwrap_or_default();
        for run in body.split(is_float_field) {
            content.extend(lower_run(cx, lw, run)?);
        }
        // Each caption is written with its text, and a numbered float's
        // caption that is not movable also with its copy as shown again,
        // which LaTeX sets in the list of figures in place of the text.
        let caption = match &fields.caption {
            Some(caption) => {
                let text = lw.lower_arg_named(cx, &caption.node, CAPTION_TEXT_ARG)?;
                let shown_again = if case.is_numbered() && !caption.is_movable() {
                    Some(lw.splice(cx, &caption.shown_again()?)?)
                } else {
                    None
                };
                Some((shown_again, text))
            }
            // A numbered float with no caption: an empty one, so that LaTeX
            // shows the number.
            None if case.is_numbered() => Some((None, Vec::new())),
            None => None,
        };
        if let Some((shown_again, text)) = caption {
            let mut shapes = Vec::new();
            let mut slots = Vec::new();
            // Without the hook, nothing makes LaTeX leave out the number of
            // an unnumbered float's caption but `\caption*`.
            if !hook && case == FloatCase::CapOnly {
                lw.require(&Name::from(packages::CAPTION));
                shapes.push(LatexArgShape::Star);
            }
            if let Some(shown_again) = shown_again {
                shapes.push(LatexArgShape::Optional);
                slots.push(shown_again);
            }
            shapes.push(LatexArgShape::Mandatory);
            slots.push(text);
            content.push(command(cx, lw, CAPTION_FIELD, shapes, slots)?);
        }
        let mut labels = Vec::new();
        let point = float_point(lw.addr());
        for (mention, written) in label_uses(fields).iter().enumerate() {
            labels.push(refs::stage_label(cx, lw, point, mention, &written.text)?);
        }
        match (&fields.caption, case) {
            (Some(caption), FloatCase::CapOnly) if !labels.is_empty() => {
                // No number to refer to: an anchor here, and the labels
                // showing the caption, as an unnumbered heading's do.
                lw.require(&Name::from(packages::HYPERREF));
                content.push(command(cx, lw, preamble::PHANTOMSECTION_COMMAND, Vec::new(), Vec::new())?);
                let group = refs::stage_label_group(cx, lw, labels, false)?;
                if label_hooks {
                    let shown = shown(cx, lw, caption)?;
                    content.push(refs::stage_labels_with_display_text(cx, lw, shown, group)?);
                } else {
                    content.extend(group);
                }
            }
            _ => content.extend(refs::stage_label_group(cx, lw, labels, false)?),
        }
        let environment = if hook {
            let type_arg = vec![raw(cx, lw, &environment_name)?];
            let case_arg = vec![raw(cx, lw, case.as_str())?];
            lw.pres_slots_with(
                cx,
                &ElementName::from(ENVIRONMENT),
                LatexEnvironmentPayload::new(ENVIRONMENT_NAME, [LatexArgShape::Mandatory, LatexArgShape::Mandatory]),
                vec![
                    (String::from(ARG_SLOT), type_arg),
                    (String::from(ARG_SLOT), case_arg),
                    (String::from(BODY_SLOT), content),
                ],
            )?
        } else {
            let mut shapes = Vec::new();
            let mut slots = Vec::new();
            if !placement.is_empty() {
                shapes.push(LatexArgShape::Optional);
                slots.push((String::from(ARG_SLOT), vec![raw(cx, lw, placement.as_str())?]));
            }
            slots.push((String::from(BODY_SLOT), content));
            lw.pres_slots_with(
                cx,
                &ElementName::from(ENVIRONMENT),
                LatexEnvironmentPayload::new(&environment_name, shapes),
                slots,
            )?
        };
        emitted.push(environment);
        Ok(Lowering::Emit(emitted))
    }
}

/// Returns the float's rule on the `latex-recomposed` backend,
/// [`LATEX_RULE`], the default on that backend only. It tests a float's
/// content against the content handlers `handlers`, asks the handler that
/// accepts it for the content's properties, and writes the float types'
/// compiled words `words`. Its declaration holds `reads`, the reads of every
/// contributed content handler.
fn latex_rule(handlers: Arc<Handlers>, words: Arc<TypeWords>, reads: &[ContentPropertiesReads]) -> LoweringRule {
    let decl = LoweringDecl::new()
        .reads_opt(ANCHORS)
        .reads_opt(COUNTERS)
        .reads_opt(SAFE_LABELS)
        .requires(CHECK_HANDLERS)
        .option::<LatexRecomposedRenderOptions>()
        .produces(DEFINITION)
        .produces(ENVIRONMENT)
        .produces(MACRO)
        .produces(RAW);
    let decl = reads.iter().fold(decl, |decl, reads| reads.declare_in(decl));
    LoweringRule::new(
        LATEX_RULE,
        FLOAT,
        decl,
        Arc::new(FloatLatexRule { handlers, words }),
        DefaultMark::OnBackends(vec![BACKEND.into()]),
    )
    .docs(
        "a float lowers to the LaTeX hook environment `flmFloat` over its LaTeX float \
         environment and case, or with `float_hook` off to that environment, around its content, \
         `\\caption{…}` and its labels, after the declaration of its type's reference type; the \
         environment is the type's, starred where the content is shown wider than \
         `float_starred_past_width`; a caption that holds content tied to its place, such as a \
         footnote, is also written as shown again, as a numbered float's `\\caption[…]` and as an \
         unnumbered float's display text",
    )
}

/// Registers what the feature contributes to the `latex-recomposed` backend:
/// the peer declarations of the backend, of the LaTeX constructs the rule
/// stages and of the safe-labels table it reads; the definition piece, as a
/// peer contribution to the service slot of definition pieces
/// ([`preamble::SLOT`]); and the build hook that compiles the float types'
/// words and declares [`latex_rule`], in the second round of the registry
/// build, once every content handler is known ([`DeclareRule`]). A peer declaration
/// ([`PeerName`](crate::core::registry::PeerName)) tells the registry build
/// that another feature owns a name. A registry without the LaTeX features
/// therefore builds, with the rule set aside (excluded from rule selection;
/// see [`PeerName`](crate::core::registry::PeerName)).
pub(super) fn register(b: &mut FeatureBuilder<'_>, handlers: Arc<Handlers>) -> Result<(), BuildError> {
    b.peer_backend(
        BACKEND,
        "the latex-recomposed backend, on which the recomposition rule is the default",
    )?;
    b.peer_element::<LatexDefinitionPayload>(
        DEFINITION,
        "the LaTeX family's definition construct, which the recomposition rule stages for the \
         declaration of a float type's reference type",
    )?;
    b.peer_element::<LatexEnvironmentPayload>(
        ENVIRONMENT,
        "the LaTeX family's environment construct, which the recomposition rule stages for the \
         float",
    )?;
    b.peer_element::<LatexMacroPayload>(
        MACRO,
        "the LaTeX family's macro-call construct, which the recomposition rule stages for the \
         caption and the labels",
    )?;
    b.peer_element::<LatexRawPayload>(
        RAW,
        "the LaTeX family's raw node construct, in which the environment's arguments, the \
         reference type's keys and a label are written",
    )?;
    b.peer_table::<SafeLabels>(
        SAFE_LABELS.name(),
        "the references feature's safe-labels table, which the recomposition rule reads for the \
         safe label of each label",
    )?;
    b.peer_slot::<LatexPreambleDef>(preamble::SLOT, Arc::new(definition_piece()))?;
    let words = Arc::new(TypeWords::default());
    b.finalizer(Arc::new(DeclareRule { handlers, words }))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::stdlib::backends::latex::preamble::piece_id;

    #[test]
    fn the_piece_is_named_as_its_identifier_says_and_requests_the_caption_package() {
        let piece = definition_piece();
        assert_eq!(piece.id, piece_id(PIECE_NAME));
        assert_eq!(piece.id.as_str(), PIECE);
        assert_eq!(piece.requires, [Name::from(packages::CAPTION)]);
    }

    #[test]
    fn the_piece_defines_the_environment_and_the_set_up_of_each_case_and_not_the_option_defaults() {
        let piece = definition_piece();
        for case in FloatCase::ALL {
            let name = format!("\\{SET_USE_CONFIG_PREFIX}{}{{", case.as_str());
            assert!(piece.content.contains(&name), "{name}");
            let placement = format!("\\providecommand\\{PLACEMENT_ARGS_PREFIX}{}", case.as_str());
            assert!(!piece.content.contains(&placement), "{placement}");
        }
        assert!(piece.content.contains("\\ProvideDocumentEnvironment{flmFloat}{m m}"));
        assert!(piece.content.contains("\\flm@float@caption*"));
        assert!(piece.content.contains("\\flm@float@begin\\flmFloatPreamble}"));
        assert!(!piece.content.contains("\\providecommand\\flmFloatPreamble"));
    }

    #[test]
    fn the_case_follows_the_number_and_the_caption() {
        assert_eq!(FloatCase::of(true, true).as_str(), "NumCap");
        assert_eq!(FloatCase::of(true, false).as_str(), "NumOnly");
        assert_eq!(FloatCase::of(false, true).as_str(), "CapOnly");
        assert_eq!(FloatCase::of(false, false).as_str(), "Bare");
        assert!(FloatCase::NumOnly.is_numbered() && !FloatCase::CapOnly.is_numbered());
    }
}
