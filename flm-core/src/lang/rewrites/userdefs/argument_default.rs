//! The compilation of the default value of an argument whose value is not content
//! ([`ArgumentValueReader`](crate::lang::mint::ArgumentValueReader)).
//!
//! A definition writes the default value of such an argument as the content between the
//! delimiters of the argument: `numbered=false` for the argument `[numbered=false]`. The
//! compiler adds the delimiters and reads the text as an argument of the declared kind, with
//! the parser that reads the argument in a use. A placeholder in it is therefore a node inside
//! a key, an item or the value of a key.
//!
//! The compiled tree holds one node, which has this one argument. At each use that leaves the
//! argument out, the placeholders of the tree are replaced, and the value reader of the kind
//! reads the argument of the node, as it reads the argument of a use.

use std::sync::Arc;

use techy::core::constructs::{ConstructParser, ConstructParserResult, ParseContext};
use techy::core::node::{BuildId, CallableData, ChildRegion, NodeKind, ParsedArgument, ParsedArguments, ParsedSlots};
use techy::core::specs::CallableSpec;
use techy::core::ParsingStateDelta;
use techy::error::Diagnostic;
use techy::latexlike::InvocationSyntaxData;
use techy::source::{Source, SourceSpan};

use crate::lang::build::BuiltLang;
use crate::lang::flm::{Flm, FlmCallableType};
use crate::lang::mint::{mint_unwritten, unknown_keys, ArgDef, ElementDef, MintError, SyntaxDef};
use crate::lang::origin::{FlmDiagnostic, FlmOrigin};
use crate::lang::rewrites::userdefs::diagnostics::{BadDefinition, DefinitionProblem};
use crate::lang::rewrites::userdefs::template::{
    compile_template_with, compile_with_root, staging_error, CompiledTemplate, TemplateLanguage,
    TemplateSpec, TEMPLATE_PACKAGE_NAME,
};
use crate::model::element::ElementSpec;

/// The element type name of the node that holds the argument in the tree of a compiled default
/// value, `flm.userdefs.argument`.
const ARGUMENT_ELEMENT: &str = "flm.userdefs.argument";

/// Compiles `spec`, the default value of the argument that `arg` declares. For an argument
/// whose value is content, the default value is a template like any other
/// ([`compile_template_with`]).
///
/// # Errors
///
/// As [`compile_template_with`]; and `flm.userdefs.bad-definition` when the default value
/// contains the closing delimiter of the argument outside braces, or when the declaration of
/// the argument is faulty; and `flm.key-vals.unknown-key` for each key of the default value
/// that a use may not write ([`unknown_keys`]).
pub(super) fn compile_default_with(
    spec: &TemplateSpec<'_>,
    arg: &ArgDef,
    lang: &BuiltLang,
    language: &TemplateLanguage,
) -> Result<CompiledTemplate, Vec<FlmDiagnostic>> {
    let Some(reader) = arg.kind.value_reader() else {
        return compile_template_with(spec, lang, language);
    };
    let (open, close) = reader.delimiters();
    let element = ElementSpec::new(ARGUMENT_ELEMENT).docs("the default value of an argument");
    let names: [&str; 0] = [];
    let syntax = SyntaxDef::Unwritten { key: "argument".into(), args: vec![arg.clone()] };
    let declaration = ElementDef::new(TEMPLATE_PACKAGE_NAME, names, syntax, Arc::new(element));
    let argument = mint_unwritten(&declaration, lang.scoped_packages(), lang.structural()).map_err(|errors| {
        let source = Arc::new(Source::new(String::new()).with_origin(FlmOrigin::synthetic(spec.origin_label)));
        let problem = |error: &MintError| DefinitionProblem::ParseFailed { detail: error.to_string() };
        let at_start = || SourceSpan::new(&source, 0..0);
        (errors.iter())
            .map(|error| Diagnostic::error(BadDefinition::new(spec.definition, problem(error)), at_start()))
            .collect::<Vec<_>>()
    })?;
    let mut root = ArgumentRoot { spec: argument, definition: spec.definition, value: spec.text, close };
    let text = format!("{open}{}{close}", spec.text);
    let compiled =
        compile_with_root(&TemplateSpec { text: &text, ..spec.clone() }, lang, language, Some(&mut root))?;
    let argument = compiled.tree().root().child(0);
    let unknown = argument.map(|argument| unknown_keys(&argument, spec.definition)).unwrap_or_default();
    if !unknown.is_empty() {
        return Err(unknown);
    }
    Ok(compiled.of_argument(arg.kind.clone()))
}

/// The root parser of the source of a default value: the source is one argument, that of
/// `spec`, and the root holds one node with this argument.
struct ArgumentRoot<'a> {
    spec: Arc<dyn CallableSpec<Flm>>,
    definition: &'a str,
    /// The default value as the definition writes it.
    value: &'a str,
    close: char,
}

impl ArgumentRoot<'_> {
    /// Parses the one argument of `spec` as in a use of a command that declares it; returns its
    /// nodes and its record.
    ///
    /// This is what techy's
    /// [`parse_declared_arguments`](techy::core::constructs::parse_declared_arguments) does for each
    /// argument of a command. That function is not called here, because it adds a frame to the
    /// traceback of each problem, which names the command by its text in the source, and the source
    /// of a default value holds no command.
    fn argument(
        &self,
        cx: &mut ParseContext<'_, '_, Flm>,
    ) -> ConstructParserResult<Flm, (Vec<BuildId>, ParsedArgument<Flm>)> {
        let declared = &self.spec.arguments()[0];
        let state = match &declared.parsing_state_delta {
            Some(delta) => cx.derive_state(delta)?,
            None => Arc::clone(&cx.state),
        };
        let parsed = cx.with_parsing_state(state, |cx| {
            cx.with_arguments_owner(&self.spec, |cx| declared.parser.parse_argument(cx, declared))
        })?;
        Ok(match parsed {
            Some(region) => {
                let nodes = ChildRegion::new(0..region.nodes.len() as u32, region.content);
                (region.nodes, ParsedArgument::provided(Arc::clone(declared), nodes, ()))
            }
            None => (Vec::new(), ParsedArgument::absent(Arc::clone(declared))),
        })
    }
}

impl ConstructParser<Flm> for ArgumentRoot<'_> {
    type Output = BuildId;

    fn parse(
        &mut self,
        cx: &mut ParseContext<'_, '_, Flm>,
    ) -> ConstructParserResult<Flm, (BuildId, Option<Box<ParsingStateDelta<Flm>>>)> {
        let state = Arc::clone(&cx.state);
        let whole = SourceSpan::entire(cx.here().source());
        let (children, argument) = self.argument(cx)?;
        let end = cx.here().start();
        if end < whole.end() {
            let problem =
                DefinitionProblem::DefaultClosedEarly { value: self.value.to_string(), delimiter: self.close };
            let rest = SourceSpan::new(whole.source(), end..whole.end());
            cx.recover(BadDefinition::new(self.definition, problem), rest)?;
        }
        let argument = NodeKind::callable(CallableData {
            callable_type: FlmCallableType::Specials,
            name: ARGUMENT_ELEMENT.into(),
            spec: Arc::clone(&self.spec),
            arguments: ParsedArguments::from(vec![argument]),
            slots: ParsedSlots::empty(),
            invocation_syntax: InvocationSyntaxData::Specials,
        });
        let span = SourceSpan::new(whole.source(), 0..end);
        let argument = cx
            .stage_node(argument, span.clone(), Arc::clone(&state), children)
            .map_err(|error| staging_error(cx, error, span))?;
        let root = cx
            .stage_node(NodeKind::list(), whole.clone(), state, vec![argument])
            .map_err(|error| staging_error(cx, error, whole))?;
        Ok((root, None))
    }
}
