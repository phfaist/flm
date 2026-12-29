//! The by-name dispatcher: the methods of the extension API's façades, and its
//! free functions, reached by name with JSON arguments.
//!
//! The typed traits of [`api`](crate::api) are the extension API; a binding
//! whose values cross as JSON reaches the same methods through [`call`], one
//! glue function for every method. The dispatcher carries no logic of its own:
//! per handle kind, a `match` over the method names (the Rust names verbatim),
//! each arm converting the arguments ([`values`](crate::adapter::values)),
//! calling the typed method and converting the result back, lending any object
//! it answers into the call's table.
//!
//! The arms are generated from the sources under `src/api/` into the crate's
//! module `adapter::generated` (by the test `tests/api_surface.rs`); this
//! module holds the entry, the kind check, and the arms the generator cannot
//! express, each with its reason (the module `extra`).
//!
//! # The methods, by handle kind
//!
//! | Kind | Methods |
//! |---|---|
//! | `feature_builder` | `feature`, `element`, `element_type_text`, `fallback`, `override_callable`, `table`, `table_refining`, `definition_text_table`, `table_named`, `presentation_element`, `backend`, `output`, `workflow_lowering`, `stage`, `capability`, `lowering_rule`, `peer_table`, `peer_backend`, `peer_element`, `style_def`, `script_def`, `rewrite_stage`, `assembly_stage`, `require_service`, `service_slot`, `contribute_to`, `contribute_first_to`, `peer_slot`, `digest_input`, `attach`, `collection_member`, `scoped_package`, `argument_role`, `peer_argument_role`, `placeholder_function`, `late_init`, `finalizer` |
//! | `stage_cx` | `scope`, `tree_id`, `tree`, `frozen_tree`, `my_tree`, `trees`, `walk`, `addr_of`, `get`, `option`, `service`, `services`, `services_by_precedence`, `host`, `registry`, `progress` |
//! | `host_service` | `name`, `call` |
//! | `files` | `read_text` |
//! | `provider_cx` | `parse_entry`, `build_entry`, `host`, `progress` |
//! | `template_cx` | `host` |
//! | `stage_out` | `table`, `diags`, `piece` |
//! | `table_piece` | `push` |
//! | `ext_table_read` | `items` |
//! | `trees_table` | `trees`, `tree` |
//! | `walk`, `descendants` | `pull`, `elements`, `kinds` (each with the trailing count of the items of the last pull not handed over) |
//! | `trees` | `pull` |
//! | `rows`, `nodes`, `staged_nodes` | `pull`, `get` |
//! | `lowered_trees` | `trees`, `tree`, `requires`, `rounds`, `node_at` |
//! | `node` | every method of [`Node`](crate::api::techy::node::Node) |
//! | `tree` | `root` |
//! | `key_vals` | `len`, `is_empty`, `keyval`, `get`, `iter` |
//! | `key_val_entry` | `key`, `value`, `value_content` |
//! | `parsed_key_vals` | `list`, `len`, `is_empty`, `entry`, `iter`, `get` |
//! | `parsed_key_val_entry` | `node`, `key_node`, `key_nodes`, `key`, `value` |
//! | `parsed_key_val_value` | `node`, `nodes`, `content` |
//! | `expand_cx` | `stage_chars`, `definition` |
//! | `expander` | `depth`, `recursion_limit`, `lang`, `argument_values`, `instantiate`, `recover`, `diagnose` |
//! | `user_definition` | `definition`, `element_def`, `element_def_with`, `variant_for_use` |
//! | `definition_data` | `definitions` |
//! | `mode_variant` | `template`, `defaults` |
//! | `compiled_template` | `placeholders` (on a durable token too) |
//! | `element_def` | `docs`, `modes`, `weak`, `holds_template_text` (a declaration a helper made; each answers a new one) |
//! | `lowering_rule` | `docs` (answers a new rule) |
//! | `lowerer` | `rule`, `lang`, `backend`, `comment_start`, `tree_id`, `addr`, `addr_of`, `tree`, `placement`, `get`, `get_at`, `producer_of`, `option`, `lower_children`, `lower_body`, `lower_arg`, `lower_arg_named`, `lower_nodes`, `default`, `pres`, `pres_slots`, `text`, `splice`, `require`, `diagnose` (every method of [`Lowerer`](crate::api::core::lowering::Lowerer) but `lower_region`, whose node region has no data form) |
//! | `rewrite_cx` | `tree_id`, `layout`, `option` |
//! | `restager` | `restage_subtree`, `restage_children`, `restage_argument`, `restage_argument_named`, `restage_slot`, `restage_invocation`, `restage_argument_with_content`, `restage_slot_with_content`, `stage_chars`, `diagnose` |
//! | `restaged_argument` | `is_provided` |
//! | `restaged_slot` | `name` |
//! | `assembly_cx` | `sites`, `registry` |
//! | `flm_registry` | `lang` |
//! | `site` | `command`, `record` |
//! | `sites`, `ref_point_records`, `site_resolutions` | `pull`, `get` |
//! | `assembly_out` | `add`, `place`, `error_at`, `report` |
//! | `fragment` | `tree` |
//! | `piece_decl` | `default_on` (answers a new declaration) |
//! | `piece_command` | `docs` (answers a new command) |
//! | `piece_use` | `show`, `error` |
//! | `placeholder_bindings`, `staged`, `stage`, `expand`, `lower`, `lower_cx`, `library_stage`, `rewrite_stage`, `assembly_stage`, `citation_entry`, `citation_provider`, `template_module`, `referenceable`, `sectioning`, `built_lang`, `placeholder_function`, `late_init`, `finalizer`, `template_language`, `build_piece_node`, `shows_pieces` | none: they are passed back as arguments |
//! | `flm_diagnostics` | `push` |
//! | `counters` | `record`, `format` |
//! | `ref_points` | `point`, `records`, `in_document_order`, `of_tree` |
//! | `anchors` | `id` |
//! | `ref_resolutions` | `site`, `sites` |
//! | `parsed_metadata` | `value_at`, `text` |
//! | `value_bindings` | `with`, `with_value` (each answers new bindings) |
//! | `progress_scope` | `child`, `cancelled` |
//! | `pending` | `start`, `start_counted` |
//! | `task` | `scope`, `finish` |
//! | `counted` | `advance`, `scope`, `finish` |
//!
//! | Module | Functions |
//! |---|---|
//! | `core/artifact` | `media_type_of` |
//! | `lang` | `parse_fragment`, `written_origin` |
//! | `stdlib/placing` | `placing_command` |
//! | `lang/mint` | `arg_def_from_code`, `key_vals_argument` |
//! | `lang/text` | `chars_text`, `read_chars` |
//! | `lang/movable` | `tied_nodes` |
//! | `math_passthrough` | `math_rule_named`, `environment_rule_named` |
//! | `math_passthrough/latex` | `math_rule_named`, `environment_rule_named` |
//! | `core/lowering` | `chars_at_lowering`, `spelling_at_lowering`, `LoweringRule::new`, `pres_tree` |
//! | `core/piece` | `PieceDecl::tree` |
//! | `host` | `path` |
//! | `lang/copy` | `copy_pieces_into_value` |
//! | `model/doc` | `Fragment::new` |
//! | `techy/extract` | `keyvals_argument`, `parse_keyval_drop_annotations` |
//! | `lang/rewrites/blocks` | `argument_holds_blocks` |
//! | `lang/rewrites/userdefs` | `UserDefinition::new`, `DefinitionBindings::new`, `TemplateLanguage::new`, `compile_template_with`, `ValueBindings::new`, `instantiate`, `ExtraValues::over` |
//! | `stdlib/features/userdefs` | `DefinitionData::new`, `DefinitionData::entry_schema`, `element_name_under`, `expand_in_tree_rule_for`, `write_math_run` |
//! | `lang/structural` | `names` |
//! | `stdlib/backends/html` | `names` |
//! | `stdlib/backends/latex` | `names` |
//! | `stdlib/backends/latex/packages` | `names`, `package_id` |
//! | `stdlib/backends/latex/preamble` | `names`, `piece_id` |
//! | `stdlib/backends/lowering` | `LoweringStage::new`, `lowered_table_name`, `is_blank`, `stage_trimmed` |
//! | `stdlib/backends/pieces` | `names`, `pieces_of_tree`, `own_trees`, `content_trees`, `trees_placed_in_pieces`, `content_trees_outside_pieces`, `PieceCommand::new`, `piece_command` |
//! | `stdlib/backends/pres` | `names` |
//! | `stdlib/backends/text` | `names` |
//! | `stdlib/features/citations` | `names` |
//! | `stdlib/features/compose` | `names` |
//! | `stdlib/features/headings` | `names`, `heading_kinds`, `heading_node` |
//! | `stdlib/features/math` | `names`, `formula_attributes`, `equation_lines`, `formula_display`, `environment_numbered`, `line_frames`, `number_text`, `stage_tag_content`, `environment_opening`, `line_closing`, `stage_lines`, `normalize_line_newlines`, `environment_closing`, `group_opening`, `group_closing`, `group_tex`, `line_tex` |
//! | `stdlib/features/metadata` | `names` |
//! | `stdlib/features/numbering` | `names` |
//! | `stdlib/features/refpoints` | `names` |
//! | `stdlib/features/refs` | `names`, `label_fields_arg`, `label_uses`, `point_labels`, `site_targets`, `stage_label`, `stage_label_group` |
//! | `stdlib/features/xnotes` | `names` |
//!
//! # The value shapes
//!
//! Arguments and results cross in these shapes:
//!
//! - A handle is `{"@handle": {"kind", "call", "index"}}`.
//! - `Option<T>` is `T` or `null`; a method that returns nothing returns
//!   `null`.
//! - A tuple is the list of its elements (`group_delimiters()` returns
//!   `[open, close]`).
//! - A *traversal* (`walk()`, `descendants()`, `trees()`) is a handle of the
//!   kind `walk`, `descendants` or `trees`. Its method `pull` takes `[max]`
//!   and returns the next items, at most `max` of them, fewer only at the
//!   end; `trees()` hands over `[id, tree]` pairs. The entry keeps a copy of
//!   the items of the last pull.
//! - A restriction of a traversal (`elements`, `kinds`) consumes the
//!   traversal and returns the restricted one. It takes one more trailing
//!   argument: the number of items of the last pull that the binding has not
//!   handed over to the extension. The restriction applies to those items and
//!   to the items not pulled yet.
//! - A *sequence* is a handle of the kind `rows` (`items()`), `sites` (the
//!   sites of an assembly stage), `ref_point_records` (the records of a table
//!   of the reference points), `site_resolutions` (the reference sites of a
//!   resolutions table, each item the pair `[site, resolution]`), `nodes`
//!   (every list of nodes that a method returns: `children()`, `body()`, …) or
//!   `staged_nodes` (every list of staged nodes that a method returns:
//!   `lower_body()`, `restage_subtree()`, …). Its map also holds its length
//!   under `len`. Its method `get` takes `[i]` and returns the item at the
//!   index `i`, or `null`. Its method `pull` takes `[from, max, bytes]` and
//!   returns the items from the index `from`: at most `max` of them, and, for
//!   rows, no more than fit in `bytes` bytes of JSON text, the first row
//!   whatever its size.
//! - An argument of several nodes is a sequence of nodes, or a *joined list*:
//!   a list whose parts are nodes and sequences of nodes, read in order; a
//!   sequence that a script joined is `{"@content": [part, …]}`.
//!   Several staged nodes (an argument, the `emit` of a handler's result, a
//!   slot's content) are likewise a sequence of staged nodes or a joined list
//!   of staged nodes and sequences of staged nodes. The shapes below write
//!   either as `[staged, …]`.
//! - `&[u8]` is the bytes in a form of an artifact's content: a string (its
//!   UTF-8 bytes), `{"text": text}` or `{"base64": text}`.
//!
//! No number may be a floating-point one, no map key may begin with `$`, and
//! a data map may not hold the key `@handle` or `@durable`, in either
//! direction ([`ExtError::Value`]). The JSON Schema that `DefinitionData::entry_schema`
//! answers is an exception: it has the keys `$ref` and `$defs`. So are the values of a
//! template, since they are data of a document: they hold any number and any map key, and a
//! map that holds a key such as `@handle` is written `{"@map": [[key, value], …]}`
//! ([`template_value_from_value`](crate::adapter::values::template_value_from_value)).
//! Such values are the second argument of `ValueBindings.with_value`, each
//! `{"value": value}` in the first argument of `ExtraValues::over`, the answer of
//! `Expander.argument_values`, and the values that a placeholder function receives and
//! returns.
//!
//! A table read by name answers `{"ext": <handle>}`, `{"trees": <handle>}`,
//! `{"lowered": <handle>}` (a handle of kind `lowered_trees`), `{"counters":
//! <handle>}`, `{"refpoints": <handle>}` (of kind `ref_points`), `{"anchors":
//! <handle>}`, `{"resolutions": <handle>}` (of kind `ref_resolutions`),
//! `{"metadata": <handle>}` (of kind `parsed_metadata`) or `{"projection":
//! <value>}`; a table of an output's files answers the projection that
//! [`artifact_set_to_value`](crate::adapter::values::artifact_set_to_value)
//! writes. An artifact pushed into a table of an output's files is the data
//! form of [`artifact_from_value`](crate::adapter::values::artifact_from_value).
//!
//! The host services' shapes: `host` takes `[name]` and answers a handle of
//! kind `files` (the `files` service) or `host_service` (any other);
//! `read_text` takes `[path]`, a qualified path, and answers a text or
//! `null`; `call` takes `[method, args]`
//! and answers data.
//!
//! The citation providers' shapes: `parse_entry` takes `[source, origin]`
//! and `build_entry` `[[part, …]]`, each part `{"text": …}`, `{"source": …}`,
//! `{"emphasized": [parts]}`, `{"strong": [parts]}` or `{"link":
//! {"address", "content": [parts]}}`; both answer a handle of kind
//! `citation_entry`. A provider is handed its requests as `[{"key"}, …]`
//! ([`citation_requests_to_value`](crate::adapter::values::citation_requests_to_value))
//! and answers one item per request, `null`, `{"error": text}` or
//! `{"entry", "identity", "warnings"}`
//! ([`citation_results_from_value`](crate::adapter::values::citation_results_from_value)).
//! A template module's `describe` answers `{"accepts", "requires",
//! "lowering", "reads", "config"}`
//! ([`template_description_from_value`](crate::adapter::values::template_description_from_value)),
//! its `files` a list of `{"name", "extension", "media_type", "text"}` or
//! `{"name", "file", "media_type"}`, `file` a qualified path (`self:img/logo.svg`)
//! ([`template_files_from_value`](crate::adapter::values::template_files_from_value)),
//! and both `files` and `render` receive the data of
//! [`template_context_to_value`](crate::adapter::values::template_context_to_value).
//!
//! The lowering façade's own shapes: an address is `{"tree", "node"}`, which a
//! point and a site hold; a staged node is a handle of kind `staged`;
//! in a tree of `pres_tree`, `{"build": staged}` takes one staged node or
//! several, each placed in order, and `pres_tree` answers a sequence of
//! staged nodes;
//! `get_at` takes `[name, node]` and answers the items of the extension's
//! table `name` at that node ([`ExtTableRead::items_at`](crate::api::core::data::table::ExtTableRead::items_at),
//! no `flm-core` counterpart), or `null` when the table is absent;
//! `pres_slots` takes its slots as `[[name, [staged, …]], …]`;
//! `LoweringRule::new` takes `[name, element, decl, body, mark]`, the
//! declaration as `{"requires", "reads", "reads_opt", "options", "produces",
//! "selection_requires", "unchecked_output"}` (lists, each optional: of names,
//! and for `unchecked_output` of `{"backend", "written", "reader"}`), the body a handle
//! of kind `lower`, the mark `"everywhere"`, `"never"` or `{"on_backends":
//! [...]}`; `pres_tree` takes `[lowerer, cx, tree]`, the tree as
//! [`pres_tree_from_value`](crate::adapter::values::pres_tree_from_value) reads it.
//!
//! The durable objects (a template language, a compiled template; see
//! [`durable`](crate::adapter::durable)): answered as a durable token `{"@durable": {"kind", "table",
//! "index"}}`, the kind `template_language` or `compiled_template`, plain data
//! a handler may keep beyond its call; passed back as an argument or as the
//! receiver of a call (a compiled template's `placeholders`), a token is
//! resolved against the durable table of the running handler's feature and
//! lent into the call as the object it names (a token of another feature's
//! table, of another registry's, or naming no entry is
//! [`ExtError::StaleDurable`]). `lang` answers a handle of kind `built_lang`,
//! recorded as the lowerer or the expander that answered it.
//! `compile_template_with` takes `[spec, lang, language]`, the specification
//! as [`template_spec_from_value`](crate::adapter::values::template_spec_from_value)
//! reads it; `instantiate` takes `[site, template, bindings]`, the bindings a
//! handle of kind `placeholder_bindings` or `value_bindings`, and answers the
//! new tree, a handle of kind `tree`; `ValueBindings.with` takes `[name,
//! tree]` and `ValueBindings.with_value` `[name, value]`, the value as
//! [`template_value_from_value`](crate::adapter::values::template_value_from_value)
//! reads it (data, in which a node, a sequence of nodes, or a joined list under the
//! key `@content` is content, and any list is a list of values). `placeholders` answers a list of `{"written", "target",
//! "path", "substitution", "function"}`, the target `{"argument": index}`,
//! `"body"`, `{"extra": name}` or `{"loop_variable": name}`, the path a list of
//! texts, the substitution and the function each a text or `null`; `defaults`
//! answers `[[index, template], …]`. `ExtraValues::over` takes `[values, base]`, the
//! values as
//! [`extra_values_from_value`](crate::adapter::values::extra_values_from_value)
//! reads them (a list of `{"name", "substitution", "value"}`, the value
//! `{"template": <handle or durable token>}`, `{"tree": <tree>}`,
//! `{"value": value}` in the form of the value of `with_value`, or
//! `"no-value"`), the base a handle of kind `placeholder_bindings` or
//! `value_bindings`, and answers a handle of kind `placeholder_bindings`.
//!
//! `Expander.argument_values` takes `[site, variant]` and answers
//! `{"arguments": [{"name", "number", "value"}, …], "body"}`, each value and the
//! body in the same form.
//!
//! The value pieces: `copy_pieces_into_value` takes `[registry, pieces,
//! anchor, content]`, `registry` a handle of kind `flm_registry`, the pieces as
//! [`value_piece_from_value`](crate::adapter::values::value_piece_from_value)
//! reads each, the content `"shown"` or `"own"`, and answers the new tree, a
//! handle of kind `tree`.
//!
//! The data-valued slots and the numbering's tables: `contribute_to`,
//! `contribute_first_to` and `peer_slot` given one of the standard
//! data-valued slots take `[slot, value]`, the value the slot's data form; a
//! point (`Counters.record`, `Counters.format`, `RefPoints.point`,
//! `Anchors.id`, `stage_label`) is `{"addr": {"tree", "node"}, "index"}`, its
//! address read in the frozen tree that it names
//! ([`tables`](crate::adapter::tables)).
//!
//! The reference points: a record is `{"id", "point", "span": {"start",
//! "end"}, "construct"}`, the point in the shape in which a `Referenceable`
//! aspect answers it, every field present, and the construct a text or `null`
//! ([`ref_point_record_to_value`](crate::adapter::values::ref_point_record_to_value)).
//! `records`, `in_document_order` and `of_tree`, which takes `[tree]`, each
//! answer a sequence, and refuse a rule.
//!
//! The resolutions: a site (`RefResolutions.site`) is written and read back as
//! a point is. A resolution is `{"resolved": {"point", "href", "display":
//! {"number", "content"}}}`, the point, the number source and the content (a
//! handle of kind `tree`) each `null` where there is none, or
//! `{"unresolved": {"target": label}}`
//! ([`resolution_to_value`](crate::adapter::values::resolution_to_value)); a
//! stage that holds a reference node at the address `addr` calls `site` with
//! `[{"addr": addr, "index": 0}]`. `sites` answers a sequence, and refuses a
//! rule.
//!
//! The registration's own shapes: `service_slot` takes `[name, arity, docs]`,
//! the arity `"single"` or `"ordered-many"`; `contribute_to`,
//! `contribute_first_to` and `peer_slot` take `[slot, value]`, the value data
//! or a handle of kind `citation_provider`, `template_module` (a handler
//! object the binding lent in) or `piece_decl`;
//! `table_refining` takes `[name, parent,
//! docs]`; `table_named` takes `[name, type, docs]`, the type one of
//! `"lowered-trees"`, `"lowered-pieces"`, `"regions"`, `"artifact-set"` or
//! `"piece"`;
//! `presentation_element` takes `[name, docs]`; `backend` takes `[{"name",
//! "native": [name, …], "lowering", "emit", "final_stage", "docs"}]`, each
//! stage a handle of kind `library_stage` (`LoweringStage::new` on the module
//! `stdlib/backends/lowering` answers one) or `stage`, `docs` optional
//! ([`backend_def_from_table`](crate::adapter::values::backend_def_from_table));
//! `output` takes `[{"name", "capability", "table", "media_type",
//! "extension", "docs"}]`, `docs` optional; `peer_table`, `peer_backend`, `peer_element` and
//! `definition_text_table` take `[name, docs]`; `style_def` and `script_def`
//! take `[{"id", "content": [part, …], "docs"}]`, each part `{"inline": text}`,
//! `{"file": path}`, `{"url": address}` or `{"table": name}`
//! ([`definition_parts_from_value`](crate::adapter::values::definition_parts_from_value)).
//! `attach` takes `[element, aspect]`, the aspect `{"BlockRoleAspect": role}`,
//! or `{"Expand": h}`, `{"Referenceable": h}`, `{"Sectioning": h}` with a
//! handle of the kind its key names
//! ([`aspect_from_value`](crate::adapter::values::aspect_from_value));
//! `collection_member` takes `[collection, member]`; `element_type_text` and `argument_role` take
//! `[name, docs]`; `peer_argument_role` takes `[name]`; `scoped_package` takes
//! `[{"name", "elements": [declaration, …], "docs"}]`, each declaration
//! read as `element` reads one; `late_init` and `finalizer` take a handle of
//! the kind `late_init` or `finalizer`; `placeholder_function` takes `[name, docs,
//! function]`, the function a handle of the kind `placeholder_function`. An
//! argument list is data, each argument a code or an argument's map, as
//! `label_fields_arg` and `arg_def_from_code` answer one.
//! A late-initialization hook's `push` takes a diagnostic in the shape a
//! stage's diagnostics take.
//!
//! The `refs` library's shapes: a label use is `{"text", "span": {"start",
//! "end"}, "label": {"ref_type", "ref_label"} | null}`; `point_labels` takes
//! a list of them and answers `[labels, malformed]`, a malformed label
//! `{"text", "span", "position"}`; `stage_label` takes `[cx, lw, point,
//! mention, written]`, the point as `Anchors.id` takes one, and answers a
//! staged node; `stage_label_group` takes `[cx, lw, [staged, …],
//! empty_group]` and answers a sequence of staged nodes. A reference point a
//! script's `Referenceable` answers is read by
//! [`ref_point_from_value`](crate::adapter::aspects::ref_point_from_value).
//!
//! The restage façade's shapes (a rewrite stage's handler): `rewrite_stage`
//! takes `[stage]`, a handle of kind `rewrite_stage` the binding lent in, its
//! declaration `{"name", "publishes", "refines", "default", "docs"}`
//! (`refines` a name or `null`; the last three optional) and its needs as a
//! stage's; the handler answers `"descend"` or `{"emit": [staged, …]}`
//! ([`restage_from_value`](crate::adapter::values::restage_from_value)). The
//! arguments, in order: `restage_subtree` and `restage_children` take
//! `[node]` and answer a sequence of staged nodes; `restage_argument` and
//! `restage_slot` take `[node, index]`, `restage_argument_named`
//! `[node, name]`, and answer a handle of kind `restaged_argument` or
//! `restaged_slot`; `restage_argument_with_content` and
//! `restage_slot_with_content` take `[node, index, [staged, …]]`;
//! `restage_invocation` takes `[node, [argument, …], [slot, …]]` and answers
//! a staged node, each bundle taken out of the call's table (a bundle given
//! a second time is refused); `stage_chars` takes `[text, like]`, `like` a
//! node; `diagnose` takes a diagnostic as `Expander.diagnose` does;
//! `RewriteCx.option` takes `[name]`; `tree_id` and `layout` take nothing
//! and answer a text (`tree#0`; `blocks`, `inline` or `inline-or-blocks`).
//!
//! The `math` library's shapes: the parts that stage, and `write_math_run`,
//! take `[cx, lw, x]` (the context, the lowerer, then a node, a frame, a
//! list of frames or several nodes) and answer a sequence of staged nodes;
//! `line_frames` takes `[reader, anchors, counters, node]`, `reader` a handle
//! of kind `stage_cx` or `lowerer` and the two flags booleans;
//! `normalize_line_newlines` takes `[content, after_line_end, inner]` and
//! answers `{"text", "trailing"}`; `group_tex` takes `[node]` and answers a
//! list of parts, each `{"tex": text}` or `{"hole": {"command", "node"}}` (the
//! node a handle), and `line_tex` takes `[content, after_line_end]`, `content`
//! several nodes, and answers `{"parts": [part, …], "trailing"}`; a line is
//! [`equation_line_to_value`](crate::adapter::values::equation_line_to_value)'s shape and a frame
//! [`line_frame_to_value`](crate::adapter::values::line_frame_to_value)'s.
//!
//! The check of movable content: `tied_nodes` takes `[nodes]`, several nodes,
//! and answers a list of `{"node", "reason"}`, the node a handle and the
//! reason `"replaced"`, `"numbered"` or `"labeled"`
//! ([`tied_node_to_value`](crate::adapter::values::tied_node_to_value)).

use serde_json::Value;

use crate::adapter::durable::{DurableKind, DurableToken};
use crate::adapter::generated;
use crate::adapter::handles::{CallTable, Entry, Handle, HandleKind, MODULE_PATHS};
use crate::adapter::values::{
    argument, check_arguments, durable_from_value, durable_table_for, handle_to_value, is_durable, Args,
};
use crate::api::lang::rewrites::userdefs::TemplateLanguage;
use crate::runtime::ExtError;

/// Calls `method` on the object `handle` stands for, with `args` (a JSON list,
/// in the method's argument order; a handle argument in its JSON shape), and
/// answers the result as JSON (a new object as a handle lent into `table`).
///
/// For a free function, `handle` is the module's handle and `method` the
/// function's name. For a constructor (`UserDefinition::new`,
/// `DefinitionBindings::new`), `method` is `"Type::new"` on the module's
/// handle.
///
/// # Errors
///
/// [`ExtError::StaleHandle`], [`ExtError::Argument`] (unknown method, wrong
/// kind, bad argument), [`ExtError::Value`] (a value that cannot cross, its
/// text beginning with the method's name: "`push`: a number must be an
/// integer, not `0.5`"), and whatever the façade's method reports.
pub fn call<'c>(table: &mut CallTable<'c>, handle: Handle, method: &str, args: &Value) -> Result<Value, ExtError> {
    dispatch(table, handle, method, args).map_err(|error| named(method, error))
}

/// `error`, found while the method or function `method` ran, with `method`
/// named: an argument error found below the arm (a stale node in a list, a
/// handle of the wrong kind) names the method it was found in, and so does
/// a value that cannot cross. Both routes of a request name it so
/// ([`call`], and the guest client's typed route).
pub(crate) fn named(method: &str, error: ExtError) -> ExtError {
    match error {
        ExtError::Argument { method: found, detail } if found.is_empty() => {
            ExtError::Argument { method: method.to_string(), detail }
        }
        ExtError::Value { detail } => ExtError::Value { detail: format!("`{method}`: {detail}") },
        other => other,
    }
}

/// [`call`], before the method is named in its argument errors.
fn dispatch<'c>(table: &mut CallTable<'c>, handle: Handle, method: &str, args: &Value) -> Result<Value, ExtError> {
    check_all(handle, method, args)?;
    let resolved = resolve_durables(table, args)?;
    let args = Args::new(resolved.as_ref().unwrap_or(args))?;
    if handle.kind == HandleKind::Module {
        let path = usize::try_from(handle.index)
            .ok()
            .and_then(|index| MODULE_PATHS.get(index))
            .filter(|_| handle.call == 0)
            .ok_or_else(|| {
                argument(format!(
                    "a module handle must have the call 0 and an index below {}, not the call {} and the index {}",
                    MODULE_PATHS.len(),
                    handle.call,
                    handle.index
                ))
            })?;
        return generated::module(table, path, method, &args);
    }
    let lent = table.entry(handle)?.kind();
    if lent != handle.kind {
        return Err(ExtError::Argument {
            method: String::new(),
            detail: format!(
                "the object at index {} of the running call is of the kind `{}`, not `{}`",
                handle.index,
                lent.name(),
                handle.kind.name()
            ),
        });
    }
    generated::dispatch_kind(table, handle, method, &args)
}

/// Whether the argument `position` of the method or function `method` on the object `handle`
/// holds values of a template
/// ([`TemplateValue`](crate::api::lang::rewrites::userdefs::TemplateValue)). Such a value is
/// data of a document, with any number and any map key, whose form writes a key of its own as
/// data ([`template_value_from_value`](crate::adapter::values::template_value_from_value)).
fn holds_template_values(handle: Handle, method: &str, position: usize) -> bool {
    matches!(
        (handle.kind, method, position),
        (HandleKind::ValueBindings, "with_value", 1) | (HandleKind::Module, "ExtraValues::over", 0)
    )
}

/// Checks each of the arguments `args` of a call of `method` on `handle`
/// ([`check_arguments`]), but those that hold values of a template.
///
/// # Errors
///
/// As [`check_arguments`].
fn check_all(handle: Handle, method: &str, args: &Value) -> Result<(), ExtError> {
    let Value::Array(items) = args else { return check_arguments(args) };
    let mut checked = items.iter().enumerate().filter(|(position, _)| !holds_template_values(handle, method, *position));
    checked.try_for_each(|(_, item)| check_arguments(item))
}

/// The arguments with every durable token among them (`{"@durable": …}`, an
/// argument of the list) resolved against the call's durable table and lent
/// into the call as the object it names, written as that object's handle:
/// every arm then takes a durable object as it takes a per-call one. `None`
/// when the list holds no durable token.
///
/// # Errors
///
/// A token that is not well formed ([`ExtError::Argument`]); a token the
/// call's durable table does not hold ([`ExtError::StaleDurable`]); a token
/// in a call that holds no durable table ([`ExtError::Argument`]).
fn resolve_durables(table: &mut CallTable<'_>, args: &Value) -> Result<Option<Value>, ExtError> {
    let Value::Array(list) = args else { return Ok(None) };
    if !list.iter().any(is_durable) {
        return Ok(None);
    }
    let mut out = Vec::with_capacity(list.len());
    for item in list {
        if is_durable(item) {
            out.push(handle_to_value(lend_durable(table, item)?));
        } else {
            out.push(item.clone());
        }
    }
    Ok(Some(Value::Array(out)))
}

/// The durable object the token `value` names, resolved against the call's
/// durable table and lent into the call: its handle. A durable token given
/// as the receiver of a call (a compiled template's `placeholders`) is lent
/// so too, by the call native.
///
/// # Errors
///
/// As [`resolve_durables`].
pub(crate) fn lend_durable(table: &mut CallTable<'_>, value: &Value) -> Result<Handle, ExtError> {
    lend_durable_token(table, durable_from_value(value)?)
}

/// The durable object `token` names, resolved against the call's durable
/// table and lent into the call: its handle ([`lend_durable`], the token
/// read).
///
/// # Errors
///
/// As [`resolve_durables`], but for the token's form.
pub(crate) fn lend_durable_token(table: &mut CallTable<'_>, token: DurableToken) -> Result<Handle, ExtError> {
    let durable = durable_table_for(table, token)?;
    let entry = match token.kind {
        DurableKind::TemplateLanguage => {
            durable.template_language(token)?;
            Entry::TemplateLanguage(TemplateLanguage::from_token(token))
        }
        DurableKind::CompiledTemplate => Entry::CompiledTemplate(Box::new(durable.compiled_template(token)?)),
    };
    Ok(table.lend(entry))
}

/// The error of a method the object's kind does not have.
pub(crate) fn no_method(kind: HandleKind, method: &str) -> ExtError {
    ExtError::Argument {
        method: String::new(),
        detail: format!("an object of the kind `{}` has no method `{method}`", kind.name()),
    }
}

/// The entry of `$handle` in `$table`, of the variant `$variant` (the kind
/// `$kind`), or the function answers the mismatch.
macro_rules! entry {
    ($table:expr, $handle:expr, $variant:ident, $kind:ident) => {
        match $table.entry($handle)? {
            $crate::adapter::handles::Entry::$variant(inner) => inner,
            other => {
                return Err($crate::adapter::values::mismatch($crate::adapter::handles::HandleKind::$kind, other.kind()))
            }
        }
    };
}
pub(crate) use entry;

/// The arms the generator cannot express, each with its reason; the generated
/// kind functions and the generated module function end in these. Each arm
/// reads its arguments and calls a function that takes them typed, which the
/// guest client's typed route calls too (the cargo feature `native`): one
/// body per hand-written method, reached by both routes of a request.
pub(crate) mod extra {
    use serde_json::Value;

    use super::no_method;
    use crate::adapter::handles::{CallTable, Entry, Handle, HandleKind, LangEntry, TableEntry};
    use crate::adapter::tables::{PointsCore, SitesCore};
    use crate::adapter::values::{
        argument, format_options_from_value, handle_to_value, mismatch, node_from_table, Args, FromArg, IntoReply,
    };
    use crate::api::core::data::table::TableValue;
    use crate::api::core::lowering::Staged;
    use crate::api::lang::rewrites::userdefs;
    use crate::api::lang::BuiltLang;
    use crate::api::model::aspects::PointId;
    use crate::api::model::doc::{Fragment, FragmentLayout};
    use crate::api::stdlib::features::math;
    use crate::api::stdlib::features::numbering::{CounterRecord, Counters, FormatOptions, NumberSegment};
    use crate::api::stdlib::features::refpoints::{RefPointRecord, RefPointRecords, RefPoints};
    use crate::api::stdlib::features::refs::{self, Anchors, RefResolutions, Resolution, SiteId, SiteResolutions};
    use crate::api::techy::node::{Node, Tree};
    use crate::adapter::durable::DurableTemplateFacade;
    use crate::runtime::ExtError;
    use crate::sealed::Token;

    /// `StageOut::table` answers a `TablePiece` that borrows the
    /// output, which cannot be lent into the table beside it: the piece is
    /// recorded as its output's handle and the table's name, and asked for
    /// again on every push.
    pub(crate) fn stage_out(table: &mut CallTable<'_>, handle: Handle, method: &str, args: &Args<'_>) -> Result<Value, ExtError> {
        match method {
            "table" => {
                args.arity(1)?;
                Ok(handle_to_value(stage_out_table(table, handle, args.text(0)?)?))
            }
            _ => Err(no_method(HandleKind::StageOut, method)),
        }
    }

    /// The piece of the table `name` the output `out` writes, recorded
    /// ([`stage_out`]): its handle.
    ///
    /// # Errors
    ///
    /// `out` is not an output of the call; what the output answers.
    pub(crate) fn stage_out_table(table: &mut CallTable<'_>, out: Handle, name: &str) -> Result<Handle, ExtError> {
        entry!(table, out, StageOut, StageOut).table(name)?;
        Ok(table.lend(Entry::TablePiece { out, name: name.to_string() }))
    }

    /// `TablePiece::push`: the piece is resolved anew through its output's
    /// entry on every push, as [`stage_out`] recorded it.
    pub(crate) fn table_piece(table: &mut CallTable<'_>, handle: Handle, method: &str, args: &Args<'_>) -> Result<Value, ExtError> {
        match method {
            "push" => {
                args.arity(1)?;
                table_piece_push(table, handle, args.get(0).clone())?;
                Ok(Value::Null)
            }
            _ => Err(no_method(HandleKind::TablePiece, method)),
        }
    }

    /// Appends `item` to the piece `piece` ([`table_piece`]).
    ///
    /// # Errors
    ///
    /// `piece` is not a piece of the call; what the output answers.
    pub(crate) fn table_piece_push(table: &mut CallTable<'_>, piece: Handle, item: Value) -> Result<(), ExtError> {
        let (out, name) = match table.entry(piece)? {
            Entry::TablePiece { out, name } => (*out, name.clone()),
            other => return Err(mismatch(HandleKind::TablePiece, other.kind())),
        };
        entry!(table, out, StageOut, StageOut).table(&name)?.push(item)
    }

    /// `Expander::instantiate` takes the context, the use site, the template
    /// and the bindings at once, so that an argument in the wrong place is
    /// reported at the first wrong position of the four (`tests/boundary.rs`,
    /// "wrong order"); the generated arm would copy the use site first and
    /// report it before the context.
    pub(crate) fn expander(table: &mut CallTable<'_>, handle: Handle, method: &str, args: &Args<'_>) -> Result<Value, ExtError> {
        match method {
            "instantiate" => {
                args.arity(4)?;
                let handles = [handle, args.handle(0)?, args.handle(1)?, args.handle(2)?, args.handle(3)?];
                expander_instantiate(table, handles)?.into_reply(table)
            }
            "lang" => {
                args.arity(0)?;
                Ok(handle_to_value(expander_lang(table, handle)?))
            }
            _ => Err(no_method(HandleKind::Expander, method)),
        }
    }

    /// `Expander::instantiate` ([`expander`]) on the objects of `handles`:
    /// the expander, the context, the use site, the template and the
    /// bindings (of the kind `placeholder_bindings` or `value_bindings`).
    ///
    /// # Errors
    ///
    /// The first handle in the wrong place, by its position; what the
    /// expander answers.
    pub(crate) fn expander_instantiate(table: &mut CallTable<'_>, handles: [Handle; 5]) -> Result<Vec<Staged>, ExtError> {
        match table.entries_mut("instantiate", handles)? {
            [Entry::Expander(xp), Entry::ExpandCx(cx), Entry::Node(site), Entry::CompiledTemplate(template), Entry::PlaceholderBindings(bindings)] => {
                xp.instantiate(&mut **cx, &**site, &**template, &**bindings)
            }
            [Entry::Expander(xp), Entry::ExpandCx(cx), Entry::Node(site), Entry::CompiledTemplate(template), Entry::ValueBindings(bindings)] => {
                xp.instantiate(&mut **cx, &**site, &**template, &*bindings)
            }
            [_, cx, site, template, bindings] => {
                let bindings = match bindings.kind() {
                    HandleKind::ValueBindings => HandleKind::PlaceholderBindings,
                    other => other,
                };
                let expected = [
                    (cx.kind(), HandleKind::ExpandCx),
                    (site.kind(), HandleKind::Node),
                    (template.kind(), HandleKind::CompiledTemplate),
                    (bindings, HandleKind::PlaceholderBindings),
                ];
                let (actual, kind) = expected
                    .into_iter()
                    .find(|(actual, kind)| actual != kind)
                    .unwrap_or((HandleKind::Expander, HandleKind::Expander));
                Err(mismatch(kind, actual))
            }
        }
    }

    /// The built language of the expander `handle`, recorded as the
    /// expander's handle and asked of it again on every use (`Expander::lang`
    /// answers a borrow of the expander, which cannot be lent beside it): its
    /// handle.
    ///
    /// # Errors
    ///
    /// `handle` is not an expander of the call.
    pub(crate) fn expander_lang(table: &mut CallTable<'_>, handle: Handle) -> Result<Handle, ExtError> {
        entry!(table, handle, Expander, Expander);
        Ok(table.lend(Entry::BuiltLang(LangEntry::Of(handle))))
    }

    /// `FlmRegistry::lang` answers a borrow of the registry, which cannot be
    /// lent beside it: the language is recorded as the registry's handle
    /// ([`flm_registry_lang`]).
    pub(crate) fn flm_registry(table: &mut CallTable<'_>, handle: Handle, method: &str, args: &Args<'_>) -> Result<Value, ExtError> {
        match method {
            "lang" => {
                args.arity(0)?;
                Ok(handle_to_value(flm_registry_lang(table, handle)?))
            }
            _ => Err(no_method(HandleKind::FlmRegistry, method)),
        }
    }

    /// The built language of the registry `handle`, recorded as
    /// [`expander_lang`] records an expander's: its handle.
    ///
    /// # Errors
    ///
    /// `handle` is not a registry of the call.
    pub(crate) fn flm_registry_lang(table: &mut CallTable<'_>, handle: Handle) -> Result<Handle, ExtError> {
        entry!(table, handle, FlmRegistry, FlmRegistry);
        Ok(table.lend(Entry::BuiltLang(LangEntry::Of(handle))))
    }

    /// The built language of the lowerer `handle`, recorded as
    /// [`expander_lang`] records an expander's: its handle.
    ///
    /// # Errors
    ///
    /// `handle` is not a lowerer of the call.
    pub(crate) fn lowerer_lang(table: &mut CallTable<'_>, handle: Handle) -> Result<Handle, ExtError> {
        entry!(table, handle, Lowerer, Lowerer);
        Ok(table.lend(Entry::BuiltLang(LangEntry::Of(handle))))
    }

    /// A table as a rule's lowerer answers it ([`lowerer_get`]), its objects
    /// lent or recorded in the call's table.
    pub(crate) enum LowererTable<'c> {
        /// A projection, as data.
        Projection(Value),
        /// The numbering feature's counters table, recorded
        /// ([`TableEntry::Recorded`]): its handle.
        Counters(Handle),
        /// The table of the reference points, recorded: its handle.
        RefPoints(Handle),
        /// The references feature's anchors table, recorded: its handle.
        Anchors(Handle),
        /// The references feature's resolutions table, recorded: its handle.
        Resolutions(Handle),
        /// An extension's own table, a rewrite's trees, a backend's lowered
        /// trees or the parsed texts of the metadata, as an owned copy.
        Owned(TableValue<'c>),
    }

    /// `{"projection": data}`, `{"counters": handle}`, `{"refpoints":
    /// handle}`, `{"anchors": handle}`, `{"resolutions": handle}`, or an owned
    /// table as `TableValue`'s reply writes it.
    impl<'c> IntoReply<'c> for LowererTable<'c> {
        fn into_reply(self, table: &mut CallTable<'c>) -> Result<Value, ExtError> {
            match self {
                LowererTable::Projection(projection) => Ok(serde_json::json!({ "projection": projection })),
                LowererTable::Counters(handle) => Ok(serde_json::json!({ "counters": handle_to_value(handle) })),
                LowererTable::RefPoints(handle) => Ok(serde_json::json!({ "refpoints": handle_to_value(handle) })),
                LowererTable::Anchors(handle) => Ok(serde_json::json!({ "anchors": handle_to_value(handle) })),
                LowererTable::Resolutions(handle) => Ok(serde_json::json!({ "resolutions": handle_to_value(handle) })),
                LowererTable::Owned(owned) => owned.into_reply(table),
            }
        }
    }

    /// The table `name` as the lowerer `handle` answers it: the counters,
    /// reference points, anchors and resolutions tables recorded
    /// ([`TableEntry::Recorded`]), since their façades borrow the lowerer; an
    /// extension's own table, a rewrite's trees, a backend's lowered trees and
    /// the parsed texts of the metadata as owned copies
    /// ([`get_owned`](crate::sealed::LowererCore::get_owned)); any other
    /// table as its projection.
    ///
    /// # Errors
    ///
    /// `handle` is not a lowerer of the call; what the lowerer answers.
    pub(crate) fn lowerer_get<'c>(table: &mut CallTable<'c>, handle: Handle, name: &str) -> Result<Option<LowererTable<'c>>, ExtError> {
        enum Got {
            None,
            Projection(Value),
            Counters,
            RefPoints,
            Anchors,
            Resolutions,
            Owned,
        }
        /// The entry of the table `name` of the lowerer `lowerer`, recorded.
        fn recorded<T>(lowerer: Handle, name: &str) -> TableEntry<T> {
            TableEntry::Recorded { lowerer, name: name.to_string() }
        }
        let got = match entry!(table, handle, Lowerer, Lowerer).get(name)? {
            None => Got::None,
            Some(TableValue::Projection(value)) => Got::Projection(value),
            Some(TableValue::Counters(_)) => Got::Counters,
            Some(TableValue::RefPoints(_)) => Got::RefPoints,
            Some(TableValue::Anchors(_)) => Got::Anchors,
            Some(TableValue::Resolutions(_)) => Got::Resolutions,
            Some(TableValue::Ext(_) | TableValue::Trees(_) | TableValue::Lowered(_) | TableValue::Metadata(_)) => Got::Owned,
        };
        Ok(match got {
            Got::None => None,
            Got::Projection(projection) => Some(LowererTable::Projection(projection)),
            Got::Counters => Some(LowererTable::Counters(table.lend(Entry::Counters(recorded(handle, name))))),
            Got::RefPoints => Some(LowererTable::RefPoints(table.lend(Entry::RefPoints(recorded(handle, name))))),
            Got::Anchors => Some(LowererTable::Anchors(table.lend(Entry::Anchors(recorded(handle, name))))),
            Got::Resolutions => Some(LowererTable::Resolutions(table.lend(Entry::RefResolutions(recorded(handle, name))))),
            Got::Owned => entry!(table, handle, Lowerer, Lowerer).get_owned(Token::new(), name)?.map(LowererTable::Owned),
        })
    }

    /// Declares `$with`, which gives `f` the façade that the handle of a
    /// table of the kind `$kind` stands for: the façade lent, or asked of the
    /// lowerer again, as the variant `$answer` of [`TableValue`], for a
    /// recorded one. `$what` names the table in the refusal of a recorded
    /// name that the lowerer answers with another table.
    macro_rules! with_table {
        ($with:ident, $facade:ident, $kind:ident, $answer:ident, $what:literal) => {
            fn $with<R>(
                table: &mut CallTable<'_>,
                handle: Handle,
                f: impl FnOnce(&dyn $facade) -> Result<R, ExtError>,
            ) -> Result<R, ExtError> {
                let (lowerer, name) = match table.entry(handle)? {
                    Entry::$kind(TableEntry::Lent(facade)) => return f(&**facade),
                    Entry::$kind(TableEntry::Recorded { lowerer, name }) => (*lowerer, name.clone()),
                    other => return Err(mismatch(HandleKind::$kind, other.kind())),
                };
                match entry!(table, lowerer, Lowerer, Lowerer).get(&name)? {
                    Some(TableValue::$answer(facade)) => f(&*facade),
                    _ => Err(argument(format!(concat!("the table `{}` must be the ", $what), name))),
                }
            }
        };
    }

    with_table!(with_counters, Counters, Counters, Counters, "numbering feature's counters table");
    with_table!(with_refpoints, RefPoints, RefPoints, RefPoints, "table of the reference points");
    with_table!(with_anchors, Anchors, Anchors, Anchors, "references feature's anchors table");
    with_table!(with_resolutions, RefResolutions, RefResolutions, Resolutions, "references feature's resolutions table");

    /// The identifier of a reference point or of a reference site as a
    /// request gives it, read back by a table's façade, or by a rule's
    /// lowerer, in the frozen trees that it reaches ([`PointsCore`],
    /// [`SitesCore`]), which no argument conversion can do.
    pub(crate) enum KeyArg<'a> {
        /// As data, `{ addr: { tree, node }, index }`: a request sent as JSON.
        Data(&'a Value),
        /// By its parts: the guest client's typed route.
        #[cfg(feature = "native")]
        Parts {
            /// The tree's identifier, as written (`tree#0`).
            tree: String,
            /// The node's index in the tree.
            node: usize,
            /// The index of the point or of the site among the node's.
            index: u32,
        },
    }

    impl KeyArg<'_> {
        /// The point, read back by `points` for its method `method`.
        fn read_point<P: PointsCore + ?Sized>(&self, points: &P, method: &str) -> Result<PointId, ExtError> {
            match self {
                KeyArg::Data(value) => points.point_from_value(Token::new(), method, value),
                #[cfg(feature = "native")]
                KeyArg::Parts { tree, node, index } => points.point_at(Token::new(), method, tree, *node, *index),
            }
        }

        /// The site, read back by `sites` for its method `method`.
        fn read_site<S: SitesCore + ?Sized>(&self, sites: &S, method: &str) -> Result<SiteId, ExtError> {
            match self {
                KeyArg::Data(value) => sites.site_from_value(Token::new(), method, value),
                #[cfg(feature = "native")]
                KeyArg::Parts { tree, node, index } => sites.site_at(Token::new(), method, tree, *node, *index),
            }
        }
    }

    /// `Counters.record` and `Counters.format`: the point is read back from
    /// data by the façade, in the frozen trees its reader reaches
    /// ([`PointsCore::point_from_value`]), which no argument conversion
    /// can do; a recorded table is asked of its lowerer again.
    pub(crate) fn counters(table: &mut CallTable<'_>, handle: Handle, method: &str, args: &Args<'_>) -> Result<Value, ExtError> {
        match method {
            "record" => {
                args.arity(1)?;
                counters_record(table, handle, &KeyArg::Data(args.get(0)))?.into_reply(table)
            }
            "format" => {
                args.arity(2)?;
                let options = format_options_from_value(args.get(1))?;
                counters_format(table, handle, &KeyArg::Data(args.get(0)), &options)?.into_reply(table)
            }
            _ => Err(no_method(HandleKind::Counters, method)),
        }
    }

    /// `Counters.record` ([`counters`]) of `point` in the counters table
    /// `handle`.
    ///
    /// # Errors
    ///
    /// `handle` is not a counters table of the call; the point does not read
    /// back.
    pub(crate) fn counters_record(table: &mut CallTable<'_>, handle: Handle, point: &KeyArg<'_>) -> Result<Option<CounterRecord>, ExtError> {
        with_counters(table, handle, |counters| Ok(counters.record(point.read_point(counters, "record")?)))
    }

    /// `Counters.format` ([`counters`]) of `point` in the counters table
    /// `handle`, with `options`.
    ///
    /// # Errors
    ///
    /// As [`counters_record`]; what the table answers.
    pub(crate) fn counters_format(
        table: &mut CallTable<'_>,
        handle: Handle,
        point: &KeyArg<'_>,
        options: &FormatOptions,
    ) -> Result<Option<Vec<NumberSegment>>, ExtError> {
        with_counters(table, handle, |counters| counters.format(point.read_point(counters, "format")?, options))
    }

    /// `RefPoints.point`, its point read back as [`counters`] reads one, and
    /// the readers of several records.
    pub(crate) fn ref_points(table: &mut CallTable<'_>, handle: Handle, method: &str, args: &Args<'_>) -> Result<Value, ExtError> {
        match method {
            "point" => {
                args.arity(1)?;
                refpoints_point(table, handle, &KeyArg::Data(args.get(0)))?.into_reply(table)
            }
            "records" => {
                args.arity(0)?;
                refpoints_sequence(table, handle, |points| points.records())?.into_reply(table)
            }
            "in_document_order" => {
                args.arity(0)?;
                refpoints_sequence(table, handle, |points| points.in_document_order())?.into_reply(table)
            }
            "of_tree" => {
                args.arity(1)?;
                let tree = args.text(0)?;
                refpoints_sequence(table, handle, |points| points.of_tree(tree))?.into_reply(table)
            }
            _ => Err(no_method(HandleKind::RefPoints, method)),
        }
    }

    /// `RefPoints.point` ([`ref_points`]) of `point` in the table of the
    /// reference points `handle`.
    ///
    /// # Errors
    ///
    /// `handle` is not a table of the reference points of the call; the point
    /// does not read back.
    pub(crate) fn refpoints_point<'s>(
        table: &mut CallTable<'_>,
        handle: Handle,
        point: &KeyArg<'_>,
    ) -> Result<Option<RefPointRecord<'s>>, ExtError> {
        with_refpoints(table, handle, |points| Ok(points.point(point.read_point(points, "point")?)))
    }

    /// The records ([`ref_points`]) that the reader `read` answers from the
    /// table of the reference points `handle`.
    ///
    /// # Errors
    ///
    /// `handle` is not a table of the reference points of the call; what
    /// `read` answers.
    pub(crate) fn refpoints_sequence(
        table: &mut CallTable<'_>,
        handle: Handle,
        read: impl FnOnce(&dyn RefPoints) -> Result<RefPointRecords, ExtError>,
    ) -> Result<RefPointRecords, ExtError> {
        with_refpoints(table, handle, read)
    }

    /// `Anchors.id`, as [`counters`].
    pub(crate) fn anchors(table: &mut CallTable<'_>, handle: Handle, method: &str, args: &Args<'_>) -> Result<Value, ExtError> {
        match method {
            "id" => {
                args.arity(1)?;
                anchors_id(table, handle, &KeyArg::Data(args.get(0)))?.into_reply(table)
            }
            _ => Err(no_method(HandleKind::Anchors, method)),
        }
    }

    /// `Anchors.id` ([`anchors`]) of `point` in the anchors table `handle`.
    ///
    /// # Errors
    ///
    /// `handle` is not an anchors table of the call; the point does not read
    /// back.
    pub(crate) fn anchors_id(table: &mut CallTable<'_>, handle: Handle, point: &KeyArg<'_>) -> Result<Option<String>, ExtError> {
        with_anchors(table, handle, |anchors| Ok(anchors.id(point.read_point(anchors, "id")?)))
    }

    /// `RefResolutions.site`, its site read back as [`counters`] reads a
    /// point, and `RefResolutions.sites`.
    pub(crate) fn ref_resolutions(table: &mut CallTable<'_>, handle: Handle, method: &str, args: &Args<'_>) -> Result<Value, ExtError> {
        match method {
            "site" => {
                args.arity(1)?;
                resolutions_site(table, handle, &KeyArg::Data(args.get(0)))?.into_reply(table)
            }
            "sites" => {
                args.arity(0)?;
                resolutions_sites(table, handle)?.into_reply(table)
            }
            _ => Err(no_method(HandleKind::RefResolutions, method)),
        }
    }

    /// `RefResolutions.site` ([`ref_resolutions`]) of `site` in the
    /// resolutions table `handle`.
    ///
    /// # Errors
    ///
    /// `handle` is not a resolutions table of the call; the site does not
    /// read back.
    pub(crate) fn resolutions_site<'s>(
        table: &mut CallTable<'_>,
        handle: Handle,
        site: &KeyArg<'_>,
    ) -> Result<Option<Resolution<'s>>, ExtError> {
        with_resolutions(table, handle, |resolutions| Ok(resolutions.site(site.read_site(resolutions, "site")?)))
    }

    /// `RefResolutions.sites` ([`ref_resolutions`]) of the resolutions table
    /// `handle`.
    ///
    /// # Errors
    ///
    /// `handle` is not a resolutions table of the call; its reader is a rule.
    pub(crate) fn resolutions_sites(table: &mut CallTable<'_>, handle: Handle) -> Result<SiteResolutions, ExtError> {
        with_resolutions(table, handle, |resolutions| resolutions.sites())
    }

    /// `Lowerer.get` answers a borrow of the lowerer ([`lowerer_get`]);
    /// `Lowerer.lang` too ([`lowerer_lang`]); `Lowerer.get_at` has no façade
    /// method: `addr_of`, then `get`, then
    /// [`ExtTableRead::items_at`](crate::api::core::data::table::ExtTableRead::items_at),
    /// composed in [`lowerer_get_at`].
    pub(crate) fn lowerer(table: &mut CallTable<'_>, handle: Handle, method: &str, args: &Args<'_>) -> Result<Value, ExtError> {
        match method {
            "get" => {
                args.arity(1)?;
                lowerer_get(table, handle, args.text(0)?)?.into_reply(table)
            }
            "lang" => {
                args.arity(0)?;
                Ok(handle_to_value(lowerer_lang(table, handle)?))
            }
            "get_at" => {
                args.arity(2)?;
                let name = args.text(0)?;
                let node = node_from_table(table, args.handle(1)?)?;
                lowerer_get_at(table, handle, name, &*node)?.into_reply(table)
            }
            _ => Err(no_method(HandleKind::Lowerer, method)),
        }
    }

    /// The items of the table `name` at `node`, as the lowerer `handle`
    /// answers them (an extension's own table, restricted to the items at
    /// one node); `None` when the lowerer has no table `name`.
    ///
    /// # Errors
    ///
    /// `handle` is not a lowerer of the call; the table is not one an
    /// extension declared ([`ExtError::Argument`]); what the lowerer answers.
    pub(crate) fn lowerer_get_at(table: &mut CallTable<'_>, handle: Handle, name: &str, node: &dyn Node<'_>) -> Result<Option<Vec<Value>>, ExtError> {
        let lw = entry!(table, handle, Lowerer, Lowerer);
        let addr = lw.addr_of(node)?;
        match lw.get(name)? {
            None => Ok(None),
            Some(TableValue::Ext(read)) => Ok(Some(read.items_at(&addr))),
            Some(_) => Err(argument(format!("the table `{name}` must be a table an extension declared, whose items are data"))),
        }
    }

    /// The module functions written by hand: `line_frames`, whose first
    /// argument is one of two kinds (`stage_cx` or `lowerer`), the
    /// `FrameReader` borrowing the entry across the call; `parse_fragment`,
    /// `TemplateLanguage::new` and `compile_template_with`, which take a
    /// built language, which a recorded entry asks of its lowerer, its
    /// expander or its assembly stage's context again; `instantiate`,
    /// whose bindings are one of two kinds; `ExtraValues::over`, whose
    /// receiver is data and whose base is one of two kinds
    /// (`placeholder_bindings` or `value_bindings`); `stage_label`, whose
    /// point the lowerer reads back, as a table's façade reads one
    /// ([`counters`]); `DefinitionData::entry_schema`, whose answer is a JSON
    /// Schema, with the keys `$ref` and `$defs` that other data may not hold.
    /// Any other name is no function of the module.
    pub(crate) fn module<'c>(table: &mut CallTable<'c>, path: &str, method: &str, args: &Args<'_>) -> Result<Value, ExtError> {
        match (path, method) {
            ("stdlib/features/math", "line_frames") => {
                args.arity(4)?;
                let (anchors, counters) = (args.flag(1)?, args.flag(2)?);
                let node = <Box<dyn Node<'c> + 'c> as FromArg>::from_arg(table, args, 3)?;
                line_frames(table, args.handle(0)?, anchors, counters, &*node)?.into_reply(table)
            }
            ("lang", "parse_fragment") => {
                args.arity(4)?;
                let layout = <FragmentLayout as FromArg>::from_arg(table, args, 3)?;
                parse_fragment(table, args.handle(0)?, args.text(1)?, args.text(2)?, layout)?.into_reply(table)
            }
            ("lang/rewrites/userdefs", "TemplateLanguage::new") => {
                args.arity(1)?;
                template_language_new(table, args.handle(0)?)?.into_reply(table)
            }
            ("lang/rewrites/userdefs", "compile_template_with") => {
                args.arity(3)?;
                let spec = <userdefs::TemplateSpec as FromArg>::from_arg(table, args, 0)?;
                let language = entry!(table, args.handle(2)?, TemplateLanguage, TemplateLanguage).clone();
                compile_template_with(table, &spec, args.handle(1)?, &language)?.into_reply(table)
            }
            ("lang/rewrites/userdefs", "instantiate") => {
                args.arity(3)?;
                let site = <Box<dyn Node<'c> + 'c> as FromArg>::from_arg(table, args, 0)?;
                instantiate(table, &*site, args.handle(1)?, args.handle(2)?)?.into_reply(table)
            }
            ("lang/rewrites/userdefs", "ExtraValues::over") => {
                args.arity(2)?;
                let values = <userdefs::ExtraValues as FromArg>::from_arg(table, args, 0)?;
                extra_values_over(table, &values, args.handle(1)?)?.into_reply(table)
            }
            ("stdlib/features/refs", "stage_label") => {
                args.arity(5)?;
                let mention = <usize as FromArg>::from_arg(table, args, 3)?;
                let point = KeyArg::Data(args.get(2));
                stage_label(table, args.handle(0)?, args.handle(1)?, &point, mention, args.text(4)?)?.into_reply(table)
            }
            ("stdlib/features/userdefs", "DefinitionData::entry_schema") => {
                args.arity(0)?;
                Ok(crate::api::stdlib::features::userdefs::DefinitionData::entry_schema())
            }
            _ => Err(argument(format!("the module `{path}` has no function `{method}`"))),
        }
    }

    /// `stage_label` ([`module`]) of the label `mention` of `point`, written
    /// `written`, in the context `cx` of the lowerer `lw`.
    ///
    /// # Errors
    ///
    /// A handle of another kind, by its position; the point does not read
    /// back; what the function answers.
    pub(crate) fn stage_label(
        table: &mut CallTable<'_>,
        cx: Handle,
        lw: Handle,
        point: &KeyArg<'_>,
        mention: usize,
        written: &str,
    ) -> Result<Staged, ExtError> {
        match table.entries_mut("stage_label", [cx, lw])? {
            [Entry::LowerCx(cx), Entry::Lowerer(lw)] => {
                let point = point.read_point(&**lw, "stage_label")?;
                refs::stage_label(&mut **cx, &mut **lw, point, mention, written)
            }
            [Entry::LowerCx(_), other] => Err(mismatch(HandleKind::Lowerer, other.kind())),
            [other, _] => Err(mismatch(HandleKind::LowerCx, other.kind())),
        }
    }

    /// `line_frames` ([`module`]) with the reader `reader`, a handle of the
    /// kind `stage_cx` or `lowerer`.
    ///
    /// # Errors
    ///
    /// `reader` is an object of another kind ([`ExtError::Argument`]); what
    /// `line_frames` answers.
    pub(crate) fn line_frames<'t>(
        table: &mut CallTable<'_>,
        reader: Handle,
        anchors: bool,
        counters: bool,
        node: &dyn Node<'t>,
    ) -> Result<Vec<math::LineFrame<'t>>, ExtError> {
        match table.entry(reader)? {
            Entry::StageCx(cx) => math::line_frames(math::FrameReader::Stage(*cx), anchors, counters, node),
            Entry::Lowerer(lw) => math::line_frames(math::FrameReader::Rule(&**lw), anchors, counters, node),
            other => Err(argument(format!(
                "argument 1 must be a stage's context (`stage_cx`) or a rule's lowerer (`lowerer`), not an object of the kind `{}`",
                other.kind().name()
            ))),
        }
    }

    /// `parse_fragment` ([`module`]) of `source`, of the origin `origin`, in
    /// the layout `layout`, with the built language `lang`.
    ///
    /// # Errors
    ///
    /// `lang` is not a built language of the call; what the function
    /// answers.
    pub(crate) fn parse_fragment(
        table: &mut CallTable<'_>,
        lang: Handle,
        source: &str,
        origin: &str,
        layout: FragmentLayout,
    ) -> Result<Fragment, ExtError> {
        with_lang(table, lang, |lang| crate::api::lang::parse_fragment(lang, source, origin, layout))
    }

    /// `TemplateLanguage::new` ([`module`]) of the built language `lang`.
    ///
    /// # Errors
    ///
    /// `lang` is not a built language of the call; what the constructor
    /// answers.
    pub(crate) fn template_language_new(table: &mut CallTable<'_>, lang: Handle) -> Result<userdefs::TemplateLanguage, ExtError> {
        with_lang(table, lang, |lang| userdefs::TemplateLanguage::new(lang))
    }

    /// `compile_template_with` ([`module`]) of `spec` against the built
    /// language `lang`, in `language`.
    ///
    /// # Errors
    ///
    /// `lang` is not a built language of the call; what the function
    /// answers.
    pub(crate) fn compile_template_with(
        table: &mut CallTable<'_>,
        spec: &userdefs::TemplateSpec,
        lang: Handle,
        language: &userdefs::TemplateLanguage,
    ) -> Result<DurableTemplateFacade, ExtError> {
        with_lang(table, lang, |lang| userdefs::compile_template_with(spec, lang, language))
    }

    /// `instantiate` ([`module`]) of the template `template` with the
    /// bindings `bindings` (of the kind `placeholder_bindings` or
    /// `value_bindings`) at the use site `site`.
    ///
    /// # Errors
    ///
    /// A handle of another kind, by its position; what the function answers.
    pub(crate) fn instantiate(table: &mut CallTable<'_>, site: &dyn Node<'_>, template: Handle, bindings: Handle) -> Result<Box<dyn Tree>, ExtError> {
        match table.entries_mut("instantiate", [template, bindings])? {
            [Entry::CompiledTemplate(template), Entry::PlaceholderBindings(bindings)] => userdefs::instantiate(site, &**template, &**bindings),
            [Entry::CompiledTemplate(template), Entry::ValueBindings(bindings)] => userdefs::instantiate(site, &**template, &*bindings),
            [Entry::CompiledTemplate(_), other] => Err(mismatch(HandleKind::PlaceholderBindings, other.kind())),
            [other, _] => Err(mismatch(HandleKind::CompiledTemplate, other.kind())),
        }
    }

    /// `ExtraValues::over` ([`module`]): `values` over the bindings `base`
    /// (of the kind `placeholder_bindings` or `value_bindings`).
    ///
    /// # Errors
    ///
    /// `base` is an object of another kind.
    pub(crate) fn extra_values_over<'c>(
        table: &mut CallTable<'c>,
        values: &userdefs::ExtraValues,
        base: Handle,
    ) -> Result<Box<dyn userdefs::PlaceholderBindings + 'c>, ExtError> {
        match table.entry(base)? {
            Entry::PlaceholderBindings(base) => Ok(values.over(&**base)),
            Entry::ValueBindings(base) => Ok(values.over(&*base)),
            other => Err(mismatch(HandleKind::PlaceholderBindings, other.kind())),
        }
    }

    /// The built language `handle` stands for, given to `f`: the façade
    /// lent, or asked of its lowerer or expander again for a recorded one
    /// ([`LangEntry::Of`]).
    fn with_lang<R>(
        table: &mut CallTable<'_>,
        handle: Handle,
        f: impl FnOnce(&dyn BuiltLang) -> Result<R, ExtError>,
    ) -> Result<R, ExtError> {
        let of = match table.entry(handle)? {
            Entry::BuiltLang(LangEntry::Of(of)) => Some(*of),
            Entry::BuiltLang(LangEntry::Lent(_)) => None,
            other => return Err(mismatch(HandleKind::BuiltLang, other.kind())),
        };
        match of {
            None => match table.entry(handle)? {
                Entry::BuiltLang(LangEntry::Lent(lang)) => f(*lang),
                other => Err(mismatch(HandleKind::BuiltLang, other.kind())),
            },
            Some(of) => match table.entry(of)? {
                Entry::Lowerer(lw) => f(&*lw.lang()),
                Entry::Expander(xp) => f(&*xp.lang()),
                Entry::FlmRegistry(registry) => f(&*registry.lang()),
                other => Err(mismatch(HandleKind::Lowerer, other.kind())),
            },
        }
    }
}
