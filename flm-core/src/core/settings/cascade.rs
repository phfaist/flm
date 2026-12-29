//! This module provides the settings cascade, which combines the settings
//! written in several ranked *sources* into one value for each setting, and
//! records where each value was written.
//!
//! A host program often reads settings from several sources: for instance the
//! program's defaults, the packages that a document uses, the document's front
//! matter and the command line. The host records each value that a source
//! writes in a [`Cascade`], together with the value's *origin*, which
//! identifies where the value was written. An origin is a value of a type of
//! the host that implements [`CascadeOrigin`]: it gives the *rank* of its
//! source and, for a source that is a package, the name of the package.
//! [`Cascade::read`] then combines the values by the rules below and reads the
//! result through the [settings declaration](SettingsDecl) of each feature. It
//! reports each problem at the origin of the value at fault ([`Problem`]).
//!
//! The host defines the sources, their ranks, and the text by which a message
//! refers to an origin. The cascade reads no file and parses no notation such
//! as YAML.
//!
//! # The rule of the ranks
//!
//! For each setting, the value in effect is the value of the source of the
//! highest rank that writes the setting. This value replaces the values of the
//! sources of lower ranks as a whole, unless the value is marked as combined
//! key by key in the setting's declaration (see [Values combined key by
//! key](#values-combined-key-by-key)). Within a rank whose sources are not
//! packages, the value written last wins. Within a rank of packages, the
//! cascade applies the rule between packages (see the next section).
//!
//! The cascade keeps every value that the host records, and applies these rules
//! each time the settings are read.
//!
//! # The rule between packages
//!
//! Between the packages of one rank, the cascade decides by the `use` lists of
//! the packages. A package *reaches* the packages that it uses, directly or
//! through other packages. The host computes the packages that each package
//! reaches with
//! [`PackageCatalog::reach`](crate::core::registry::PackageCatalog::reach), and
//! gives the result ([`Reach`]) to [`Cascade::with_reach`].
//!
//! A package wins over the packages that it reaches, and no message is reported
//! in this case. For instance, if a package `my-article` uses the package
//! `article` and changes one of the values of `article`, the value of
//! `my-article` is in effect.
//!
//! Among the packages that write one setting, the cascade ignores each package
//! over which another of these packages wins. The remaining packages are
//! *peers*: two of them either do not reach each other, or reach each other
//! through a loop of `use` lists. If the peers write the same value for the
//! setting, this value is in effect. If they write different values,
//! [`Cascade::read`] reports a problem, unless a source of a higher rank also
//! writes the setting; the value of this source is then in effect. Neither the
//! order of the `use` lists nor the order in which the values are recorded
//! changes the result.
//!
//! # Values combined key by key
//!
//! A value that is not combined key by key is *decided whole*: it comes from a
//! single source, which the cascade selects by the rules above. Where a value
//! has one of the following marks ([`Mark`]) in a feature's settings
//! declaration, at any depth below a key, the cascade combines the values as
//! follows:
//!
//! - [`Mark::MergeObjectKeyValues`]: The values of a map with this mark are
//!   combined key by key. The cascade applies the rule of the ranks to each key
//!   of the map separately. The default entries of the map in the feature's
//!   declaration ([`SettingsDecl::default_entries`]) are the lowest source;
//!   therefore, a source can add or change one entry and keep the others. Where
//!   the value of a key has this mark too, its keys are combined in the same
//!   way, one level down, with the default entry of that key, if there is one,
//!   as their lowest source.
//!
//!   The schema of such a place can admit a value of another type beside the
//!   map, such as a text. The documentation of the mark states how the cascade
//!   then selects between the two forms: a value of another type that is in
//!   effect is decided whole. [`Cascade::read`] reports a value of a type that
//!   the place does not admit as a problem at its origin.
//!
//!   The keys of the combined map come in this order: the default entries
//!   first, then the keys that each source adds, sources of lower rank first
//!   and the keys of each source in the order written. A key that a source
//!   replaces keeps its position.
//!
//!   A collection of records
//!   ([`Entries::Records`](crate::core::settings::Entries::Records)) has the
//!   mark on the collection and on its entries: the sources are combined entry
//!   by entry, and within an entry field by field, over the feature's default
//!   entry of that name. A source that writes one field of an entry keeps the
//!   other fields that the lower sources give it. The value of one field is
//!   decided whole, unless its own path has the mark.
//! - [`Mark::RemoveKeyWhenValueIsFalse`]: In a map with this mark, a key whose
//!   combined value is `false` is removed. In this way, a source can remove one
//!   of the default entries.
//!
//!   Where the value of such a key is itself combined key by key (an entry of a
//!   collection of records), the rule of the ranks first decides between
//!   `false` and the other values written for the key. When the value it
//!   selects is `false`, the key is removed. Otherwise the key's value combines
//!   the values that are not `false`, and a `false` of a lower source has no
//!   effect. Peers of which one writes `false` and another does not are a
//!   problem, as peers that write different values are.
//! - [`Mark::SortObjectKeys`]: In a map with this mark, the keys are put in the
//!   order of their names, compared by Unicode code point (`Z` before `a`, `10`
//!   before `9`). In a map that is also combined key by key, the keys of each
//!   source are sorted separately: the default entries come first in the order
//!   of their names, followed by the keys that each source adds, in the order
//!   of their names.
//! - [`Mark::SetToDefaultWithNull`]: A value with this mark whose combined
//!   value is `null` is removed, so that the reader of the settings applies the
//!   setting's default.
//!
//! Each of these four marks is read at its place, whatever `type` its node
//! states.
//!
//! The cascade records the origin of each value in effect, at every depth
//! ([`KeyInEffect`]).
//!
//! # Switching a feature off
//!
//! A source can switch a feature off ([`Cascade::switch_off`]) or on
//! ([`Cascade::switch_on`]). The cascade applies the rule of the ranks to these
//! switches: the switch of the source of the highest rank that switches the
//! feature is in effect. If two peers switch the feature, one off and the
//! other on, [`Cascade::read`] reports a problem. For instance, the front
//! matter can switch on a feature that a package switches off.
//!
//! The values of the feature's keys are recorded separately, with
//! [`Cascade::set`]; a source can set keys of a feature that it switches off.
//! When the feature is off, none of its keys is read, whatever source writes
//! them. When the feature is on, its keys are combined from all sources.
//! Setting a key does not switch the feature on.
//!
//! # Settings of a feature that no package in use has
//!
//! A source can write settings for a feature that no package in use has: for
//! instance, the settings of a package that the document does not use at the
//! moment. These settings are accepted and are not read. Since the name of the
//! feature may be misspelled, [`Cascade::read`] returns a warning for each
//! source that writes such a feature, at the first origin recorded for this
//! source ([`WarningKind::UnknownFeature`]). Origins with the same rank, the
//! same [`peer`](CascadeOrigin::peer) and the same
//! [`workflow`](CascadeOrigin::workflow) count as one source. Such a feature is
//! absent from the settings in effect ([`Cascade::in_effect`]).
//!
//! # Entries declared in another feature
//!
//! The schema of an entry in a map of a feature's settings can be declared in
//! another feature. The feature that has the setting is the *owner*. The places
//! at which entries may be declared in other features are opened in the owner's
//! settings declaration ([`SettingsDecl::open_entries`]). An entry is then
//! declared at one of these places in the settings declaration of another
//! feature, with [`SettingsDecl::entry_data`] ([`EntryDecl`]). For instance,
//! the places `template_config.*.*` are opened in the settings declaration of
//! the `compose` feature, and the settings of the compose template `base` for
//! the output `html` are declared at `template_config.html.base` in the feature
//! that provides this template.
//!
//! A declaration of an entry is *in force* when the feature in which it is
//! declared and the owner both belong to the packages in use, and neither of
//! them is switched off. The cascade combines and reads the owner's settings
//! with the owner's declaration, extended with the entries in force
//! ([`declaration_in_force`]):
//!
//! - The marks of an entry's schema apply to the values written under the
//!   entry.
//! - The cascade removes from the combined settings each key that is written
//!   under an entry and is not declared in the entry's schema, and
//!   [`Cascade::read`] returns a warning for it
//!   ([`WarningKind::UndeclaredKey`]).
//! - For an entry that is not declared in any feature, the cascade uses the
//!   owner's declaration alone.
//!
//! [`Cascade::read`] reports an entry declared in two features, and an entry
//! declared at a place that is not opened in the owner's settings declaration,
//! as problems without origin.
//!
//! # Reading the combined settings
//!
//! [`Cascade::read`] reads the combined settings through the settings
//! declaration of each feature of the packages in use. It returns the settings
//! from which each package is built, the option values to set on the document
//! and on the render request, and the warnings ([`ReadSettings`]). When it
//! finds problems, it returns the problems with the warnings ([`ReadFailure`]).
//!
//! Every feature of the packages in use that has a settings declaration is
//! read, whether or not a source writes settings for it. A feature for which
//! nothing is written is read from an empty map, so that its package receives
//! the configuration that [`SettingsDecl::read`] returns for an empty map. A
//! problem found in this case has no origin.
//!
//! Before the settings are read, each path to a file in a value marked
//! [`Mark::Path`] is resolved by the origin of the value
//! ([`CascadeOrigin::resolve_path`]). For instance, a host can resolve a
//! relative path written in a file against the folder of this file. In a map
//! combined entry by entry, each entry's paths are resolved by the entry's own
//! origin, and a mark at the map applies by the type of the map
//! ([`KeyMark::applies_to`](crate::core::settings::KeyMark::applies_to)): a
//! mark on a node of type `object` covers every text in each entry.
//!
//! [`Cascade::parsing`] reads the parsing settings ([`FlmParsing`]). It applies
//! the rule of the ranks to each parsing setting separately.
//!
//! # The fields and the settings of a workflow
//!
//! Packages can write the fields of a workflow (`extends`, `outputs`,
//! `demands`, `prefer` and `docs`), which the host records with
//! [`Cascade::add_workflow_fields`]. The cascade applies the rule between
//! packages to each field of each workflow, and [`Cascade::read`] reports peers
//! that write different values. [`Cascade::workflows`] returns the fields in
//! effect of each workflow. The host converts them into a [`WorkflowDef`] with
//! [`workflow_def`], and gives this definition to the registry with
//! [`RegistryBuilder::workflow_fields`](crate::core::registry::RegistryBuilder::workflow_fields).
//! The registry build applies these fields to the workflow of the same name
//! that a feature registers, or creates the workflow when no feature registers
//! one.
//!
//! A package can also give settings to a workflow. The host records these
//! values with [`Cascade::set`], with an origin whose
//! [`CascadeOrigin::workflow`] returns the name of the workflow. These values
//! may set only keys bound to the render request ([`Bind::Render`]);
//! [`Cascade::read`] reports a value for any other key as a problem.
//!
//! # Inspecting the settings in effect
//!
//! A host can show the user the value of each setting and where it was written.
//! [`Cascade::in_effect`] returns the settings as [`Cascade::read`] combines
//! them, before it reads them through the settings declarations: for each
//! feature, whether it is switched off and where, and the value in effect of
//! each key with its origin ([`FeatureInEffect`]). [`Cascade::writes_at`] lists
//! the values that the sources write at one place of a setting, and
//! [`Cascade::decided_at`] returns the place decided whole that contains a
//! given place. [`Cascade::value`], [`Cascade::switched_off`],
//! [`Cascade::workflow_field`] and [`Cascade::parsing_in_effect`] return single
//! values in effect.

use std::borrow::Cow;
use std::cmp::Ordering;
use std::collections::{BTreeMap, BTreeSet};
use std::fmt;

use serde_json::{Map, Value};

use crate::core::registry::{PackageFactory, WorkflowDef};
use crate::core::settings::{EntryDecl, KeyMark, Mark, PackageSettings, SettingsDecl, ValueType, sort_keys, texts_at, texts_in};
use crate::lang::FlmParsing;
use crate::model::names::Name;
use crate::model::options::{Bind, OptionValues};

/// The origin of a value recorded in a [`Cascade`]: the place where the value
/// was written, as the host identifies it.
///
/// The host implements this trait on a type of its own. The cascade stores an
/// origin with each value, so that each value in effect and each problem can be
/// traced back to the place where it was written. The `Display` text of an
/// origin is the text by which a message refers to it, such as `a.yaml:2:1` or
/// `the program's defaults`. In a message, this text can follow the word "at",
/// as in `‘70’ at a.yaml:2:1`.
///
/// All origins of one rank must return the same kind of
/// [`peer`](CascadeOrigin::peer): either the name of a package for every
/// origin, in a rank of packages, or `None` for every origin, in a rank in
/// which the value written last wins.
pub trait CascadeOrigin: Clone + fmt::Display + fmt::Debug + PartialEq {
    /// Returns the rank of the origin's source. A value from a source of a
    /// higher rank replaces the values from sources of lower ranks.
    fn rank(&self) -> u32;
    /// For a value written in a package, returns the name of the package
    /// ([`PackageFactory::name`]), which is its key in the [`Reach`]. Returns
    /// `None` for a value written in any other source.
    fn peer(&self) -> Option<&str>;
    /// For a value in the settings that a package gives a workflow, returns
    /// the name of the workflow; returns `None` for any other value. Such a
    /// value may set only keys bound to the render request ([`Bind::Render`]).
    fn workflow(&self) -> Option<&str>;
    /// Returns the name of a source of a higher rank in which the user can
    /// write a setting, as a message refers to it (for instance `the
    /// document's front matter`), or `None` if there is no such source. When
    /// packages write different values for a setting, the fixes listed in the
    /// message include setting the value in this source.
    fn higher_source(&self) -> Option<&str>;
    /// Returns `path`, a text in a value marked [`Mark::Path`], in the form
    /// that the reader of the setting receives, given the place of this
    /// origin. For instance, an origin in a file can resolve a relative path
    /// against the folder of the file. Returns `Ok(None)` to leave the path as
    /// written.
    ///
    /// # Errors
    ///
    /// Returns a message when `path` cannot be used at this origin.
    /// [`Cascade::read`] reports this message as a [`Problem`] at this origin.
    fn resolve_path(&self, path: &str) -> Result<Option<String>, String>;
}

/// The packages that each package *reaches*: the packages that it uses,
/// directly or through other packages.
///
/// The keys of the map are the names of packages ([`PackageFactory::name`]).
/// The value of a key is the set of the names of the packages that this
/// package reaches.
/// [`PackageCatalog::reach`](crate::core::registry::PackageCatalog::reach)
/// computes it. A package wins over the packages that it reaches; see [the rule
/// between packages](self#the-rule-between-packages).
pub type Reach = BTreeMap<Name, BTreeSet<Name>>;

/// A value of a setting, as JSON data, with its origin.
#[derive(Debug, Clone, PartialEq)]
pub struct SettingValue<O> {
    /// The value.
    pub value: Value,
    /// The place where the value was written.
    pub origin: O,
}

/// A problem with the settings: a message, and the origin of the value at fault
/// when it is known.
///
/// The `Display` text of a problem is its message ([`detail`](Problem::detail)).
/// [`Cascade::read`] returns errors as problems ([`ReadFailure::errors`]), and
/// warnings as [`Warning`]s, each of which contains a problem.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Problem<O> {
    /// The origin of the value at fault, or `None` when the problem concerns no
    /// value written in a source. For instance, a problem found when a feature
    /// for which nothing is written is read from an empty map has no origin.
    pub origin: Option<O>,
    /// The message that describes the problem.
    pub detail: String,
}

/// A warning about a value that the settings accept but that may be a mistake,
/// as [`Cascade::read`] reports it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Warning<O> {
    /// The kind of the warning.
    pub kind: WarningKind,
    /// The message, and the origin of the value concerned.
    pub problem: Problem<O>,
}

/// The kinds of [`Warning`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum WarningKind {
    /// A source writes settings for a feature that no package in use has (see
    /// [Settings of a feature that no package in use
    /// has](self#settings-of-a-feature-that-no-package-in-use-has)). These
    /// settings are accepted and are not read. [`Cascade::read`] reports one
    /// warning for each source that writes the feature, at the first origin
    /// recorded for this source.
    UnknownFeature,
    /// A source writes a key under an entry declared in another feature
    /// ([`EntryDecl`]), and this key is not declared in the schema of the
    /// entry. The cascade removes the key from the combined settings.
    /// [`Cascade::read`] reports each warning at the origin of a value that
    /// writes the key.
    UndeclaredKey,
}

impl<O> fmt::Display for Problem<O> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.detail)
    }
}

impl<O: fmt::Debug> std::error::Error for Problem<O> {}

/// Returns whether the value written at `winner` wins over the value written at
/// `other`, an origin of the same rank, by the rule between packages: the
/// package of `winner` reaches the package of `other`, and the package of
/// `other` does not reach the package of `winner`. Returns `false` when one of
/// the origins is not in a package, or when both are in the same package.
fn wins_over<O: CascadeOrigin>(reach: &Reach, winner: &O, other: &O) -> bool {
    let (Some(winner), Some(other)) = (winner.peer(), other.peer()) else { return false };
    let reaches = |from: &str, to: &str| reach.get(from).is_some_and(|reached| reached.contains(to));
    winner != other && reaches(winner, other) && !reaches(other, winner)
}

/// The result of the rule of the ranks for one setting or one switch: the value
/// in effect with its origin, and the values of the peers that differ from it.
#[derive(Debug, Clone)]
struct Written<T, O> {
    value: T,
    origin: O,
    disagreeing: Vec<(T, O)>,
}

/// Applies the rule of the ranks to `writes`, the values written for one
/// setting with their origins, in the order written. Returns the position in
/// `writes` of the value in effect, and the positions of the values of the
/// peers that differ from it. Returns `None` when `writes` is empty.
///
/// The function considers only the values of the highest rank. In a rank whose
/// origins have no peer, the value written last is in effect. In a rank of
/// packages, the function ignores a value when the package of another value of
/// this rank wins over it ([`wins_over`], with `reach`). The first of the
/// remaining values is in effect, and the function returns the remaining
/// values that differ from it as the values of peers. The remaining values do
/// not depend on the order written.
// Peers must agree, and a package changes another's value only by naming it
// in its `use` list: a package added beside the others never silently
// changes a value, and each value in force comes from one source.
fn decide_at<T: PartialEq, O: CascadeOrigin>(writes: &[(&T, &O)], reach: &Reach) -> Option<(usize, Vec<usize>)> {
    let top = writes.iter().map(|(_, origin)| origin.rank()).max()?;
    let at_top: Vec<usize> = (0..writes.len()).filter(|at| writes[*at].1.rank() == top).collect();
    if !at_top.iter().any(|at| writes[*at].1.peer().is_some()) {
        return Some((*at_top.last()?, Vec::new()));
    }
    let mut counting =
        at_top.iter().copied().filter(|at| !at_top.iter().any(|other| wins_over(reach, writes[*other].1, writes[*at].1)));
    let first = counting.next()?;
    let disagreeing = counting.filter(|at| writes[*at].0 != writes[first].0).collect();
    Some((first, disagreeing))
}

impl<T: PartialEq + Clone, O: CascadeOrigin> Written<T, O> {
    /// Applies the rule of the ranks ([`decide_at`]) to `writes`, the values
    /// written for one setting with their origins, in the order written.
    /// Returns `None` when `writes` is empty.
    fn decide<'w>(writes: impl IntoIterator<Item = (&'w T, &'w O)>, reach: &Reach) -> Option<Written<T, O>>
    where
        T: 'w,
        O: 'w,
    {
        let writes: Vec<(&T, &O)> = writes.into_iter().collect();
        let (first, disagreeing) = decide_at(&writes, reach)?;
        let (value, origin) = writes[first];
        let disagreeing = disagreeing.into_iter().map(|at| (writes[at].0.clone(), writes[at].1.clone())).collect();
        Some(Written { value: value.clone(), origin: origin.clone(), disagreeing })
    }

    /// Returns the problem of the peers that write different values for the
    /// setting, if there are any, at the origin of the value in effect. `what`
    /// is the setting as the message refers to it, and `show` formats one of
    /// its values for the message. `higher_writes` is `true` when the user can
    /// write the setting in the higher source of this origin
    /// ([`CascadeOrigin::higher_source`]); in this case, the fixes listed in
    /// the message include setting the value in this source.
    fn disagreement(&self, what: &str, show: impl Fn(&T) -> String, higher_writes: bool) -> Option<Problem<O>> {
        if self.disagreeing.is_empty() {
            return None;
        }
        let values: Vec<String> = std::iter::once((&self.value, &self.origin))
            .chain(self.disagreeing.iter().map(|(value, origin)| (value, origin)))
            .map(|(value, origin)| format!("{} at {origin}", show(value)))
            .collect();
        let fixes = match self.origin.higher_source() {
            Some(higher) if higher_writes => format!(
                "make the values agree, make one of these packages use the other, or set the value in {higher}"
            ),
            _ => String::from("make the values agree, or make one of these packages use the other"),
        };
        Some(Problem {
            origin: Some(self.origin.clone()),
            detail: format!("Conflicting values for {what} in several packages: {}; {fixes}", values.join(", ")),
        })
    }
}

/// The values recorded in a [`Cascade`] for one feature. The values are
/// combined when the settings are read.
#[derive(Debug, Clone)]
struct FeatureValues<O> {
    /// The values recorded for each key, in the order recorded.
    keys: BTreeMap<String, Vec<SettingValue<O>>>,
    /// The switches recorded for the feature, in the order recorded: `true`
    /// for a source that switches the feature off, `false` for a source that
    /// switches it on.
    off: Vec<(bool, O)>,
    /// The origin of every value and every switch recorded for the feature,
    /// in the order recorded.
    written: Vec<O>,
}

impl<O> Default for FeatureValues<O> {
    fn default() -> FeatureValues<O> {
        FeatureValues { keys: BTreeMap::new(), off: Vec::new(), written: Vec::new() }
    }
}

/// Returns whether the origins `a` and `b` belong to the same source: they have
/// the same rank, the same [`peer`](CascadeOrigin::peer) and the same
/// [`workflow`](CascadeOrigin::workflow). [`Cascade::read`] uses this function
/// to report one warning for each source that writes a feature that no package
/// in use has.
fn same_source<O: CascadeOrigin>(a: &O, b: &O) -> bool {
    a.rank() == b.rank() && a.peer() == b.peer() && a.workflow() == b.workflow()
}

/// The values of the settings written in every source, each with its origin.
/// The values are combined when the settings are read, by the rules that the
/// [module documentation](self) describes.
///
/// The host records the values with [`set`](Cascade::set),
/// [`switch_off`](Cascade::switch_off), [`switch_on`](Cascade::switch_on),
/// [`set_parsing`](Cascade::set_parsing) and
/// [`add_workflow_fields`](Cascade::add_workflow_fields). It then reads the
/// combined settings with [`read`](Cascade::read),
/// [`parsing`](Cascade::parsing) and [`workflows`](Cascade::workflows). The
/// sources can be recorded in any order. Within a rank whose sources are not
/// packages, however, the values must be recorded in the order written, since
/// the value written last wins.
#[derive(Debug, Clone)]
pub struct Cascade<O: CascadeOrigin> {
    features: BTreeMap<String, FeatureValues<O>>,
    parsing: BTreeMap<String, Vec<(Value, O)>>,
    /// The values recorded for the fields of each workflow, by the name of the
    /// workflow and then by the name of the field. A workflow to which a
    /// package gives settings only is present without fields.
    workflow_fields: BTreeMap<String, BTreeMap<String, Vec<(Value, O)>>>,
    /// The packages that each package reaches, by which the cascade decides
    /// between packages of the same rank.
    reach: Reach,
}

impl<O: CascadeOrigin> Default for Cascade<O> {
    fn default() -> Cascade<O> {
        Cascade {
            features: BTreeMap::new(),
            parsing: BTreeMap::new(),
            workflow_fields: BTreeMap::new(),
            reach: Reach::new(),
        }
    }
}

/// The combined settings, read through the settings declarations of the
/// features, as [`Cascade::read`] returns them, with the warnings found while
/// reading them.
#[derive(Debug, Clone)]
pub struct ReadSettings<O> {
    /// The settings from which each package is built, by the name of the
    /// package.
    pub packages: BTreeMap<Name, PackageSettings>,
    /// The option values to set on the document.
    pub document: OptionValues,
    /// The option values to set on the render request
    /// ([`PlanRequest::render_options`](crate::core::plan::PlanRequest::render_options())).
    pub render: OptionValues,
    /// The warnings about values that the settings accept but that may be
    /// mistakes, in the order found. [`WarningKind`] describes the kinds of
    /// warnings.
    pub warnings: Vec<Warning<O>>,
}

/// The error that [`Cascade::read`] returns when the settings have problems.
/// It contains the problems and the warnings found while reading the settings,
/// so that the host can report both.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReadFailure<O> {
    /// The problems, each with the origin of the value at fault when this
    /// origin is known.
    pub errors: Vec<Problem<O>>,
    /// The warnings, as in [`ReadSettings::warnings`].
    pub warnings: Vec<Warning<O>>,
}

impl<O> Default for ReadSettings<O> {
    fn default() -> ReadSettings<O> {
        ReadSettings {
            packages: BTreeMap::new(),
            document: OptionValues::default(),
            render: OptionValues::default(),
            warnings: Vec::new(),
        }
    }
}

/// The settings in effect of one feature, as [`Cascade::in_effect`] returns
/// them: whether a source switches the feature off, and the value in effect of
/// each key that a source writes, each with its origin.
#[derive(Debug, Clone, PartialEq)]
pub struct FeatureInEffect<O> {
    /// The origin of the switch that turns the feature off, when the feature
    /// is switched off (see [Switching a feature
    /// off](self#switching-a-feature-off)). None of the keys of a feature that
    /// is switched off is in effect; [`keys`](FeatureInEffect::keys) is then
    /// empty.
    pub switched_off: Option<O>,
    /// The value in effect of each key that a source writes, by the name of
    /// the key. A key that no source writes is absent, and so is a key whose
    /// combined value is `null` and that has the mark
    /// [`Mark::SetToDefaultWithNull`].
    pub keys: BTreeMap<String, KeyInEffect<O>>,
}

/// The value in effect of one key of a feature, with its origin.
///
/// The value of a key combined key by key ([`Mark::MergeObjectKeyValues`]) is
/// made of the values of several sources. For such a key,
/// [`entry_origins`](KeyInEffect::entry_origins) and
/// [`below`](KeyInEffect::below) give the origin of each key of the value, at
/// every depth. [`origin_at`](KeyInEffect::origin_at) returns the origin of the
/// value at a given place below the key.
#[derive(Debug, Clone, PartialEq)]
pub struct KeyInEffect<O> {
    /// The value in effect, as JSON data, with each path to a file
    /// ([`Mark::Path`]) resolved by its origin ([`CascadeOrigin::resolve_path`]).
    /// For a key combined key by key, the value is the feature's default
    /// combined with the values of the sources (see [Values combined key by
    /// key](self#values-combined-key-by-key)).
    pub value: Value,
    /// The origin of the value. For a key combined key by key, this is the
    /// origin of the highest rank among the values combined, and the one
    /// recorded last among several origins of this rank.
    pub origin: O,
    /// For a key combined key by key, the origin of each key of the value that
    /// a source writes, by the name of the key: the origin of the value that
    /// gives the key its value. A key of the feature's default that no source
    /// writes has no origin here. A key that is removed from
    /// [`value`](KeyInEffect::value) still has an origin here: a key whose
    /// combined value is `false` in a map marked
    /// [`Mark::RemoveKeyWhenValueIsFalse`], or `null` with the mark
    /// [`Mark::SetToDefaultWithNull`]. Empty for a key decided whole.
    pub entry_origins: BTreeMap<String, O>,
    /// For each key of the value that is itself combined key by key, the
    /// origins of the keys below it, in the same form, at every depth. A key
    /// with no origin recorded below it is absent.
    pub below: BTreeMap<String, EntryOrigins<O>>,
}

/// The origins of the keys of a value combined key by key, at one level below
/// a key of a feature ([`KeyInEffect::below`]).
#[derive(Debug, Clone, PartialEq)]
pub struct EntryOrigins<O> {
    /// The origin of each key of the value that a source writes, by the name
    /// of the key, as in [`KeyInEffect::entry_origins`].
    pub entry_origins: BTreeMap<String, O>,
    /// For each key of the value that is itself combined key by key, the
    /// origins of the keys below it.
    pub below: BTreeMap<String, EntryOrigins<O>>,
}

impl<O> Default for EntryOrigins<O> {
    fn default() -> EntryOrigins<O> {
        EntryOrigins { entry_origins: BTreeMap::new(), below: BTreeMap::new() }
    }
}

impl<O> EntryOrigins<O> {
    /// Returns whether no origin is recorded, at any depth.
    fn is_empty(&self) -> bool {
        self.entry_origins.is_empty() && self.below.is_empty()
    }
}

impl<O> KeyInEffect<O> {
    /// Returns the origin of the value at `path` below this key. `path`
    /// contains the names of the keys, outermost first.
    ///
    /// For a place that no source writes (a value of the feature's default),
    /// and for a place inside a value decided whole, returns the origin of the
    /// closest value above the place.
    pub fn origin_at(&self, path: &[&str]) -> &O {
        let mut names = path.iter().copied();
        self.origin_along(|_| names.next())
    }

    /// Returns the origin of the value at `path` below this key, as
    /// [`origin_at`](KeyInEffect::origin_at) does. `path` contains the names of the keys,
    /// outermost first, separated by dots, as in
    /// [`SettingsError::path`](crate::core::settings::SettingsError::path); `None` is the key
    /// itself, and an empty text is a key whose name is empty.
    fn origin_at_dotted(&self, path: Option<&str>) -> &O {
        let mut rest = path;
        self.origin_along(|origins| {
            let (name, _, after) = first_name(origins, rest?)?;
            rest = after;
            Some(name)
        })
    }

    /// Returns the origin of the value reached from this key along the names that `next_name`
    /// returns, or of the closest value above it that has an origin. `next_name` receives the
    /// origins at the level reached, and returns `None` when the path ends there.
    fn origin_along<'p>(&self, mut next_name: impl FnMut(&BTreeMap<String, O>) -> Option<&'p str>) -> &O {
        let mut origin = &self.origin;
        let (mut origins, mut below) = (&self.entry_origins, &self.below);
        while let Some(name) = next_name(origins) {
            let Some(at) = origins.get(name) else { break };
            origin = at;
            let Some(level) = below.get(name) else { break };
            (origins, below) = (&level.entry_origins, &level.below);
        }
        origin
    }
}

/// Returns the entry of `entries` with which `path` begins, as the name of the entry, its
/// value and the rest of the path, `None` where the path ends at this entry. The names in
/// `path` are separated by dots, and a name can itself contain dots, as the name of a
/// placeholder function often does (`myext.fullname`). Where several names of `entries` match,
/// the longest one is returned.
fn first_name<'p, 'e, T>(
    entries: &'e BTreeMap<String, T>,
    path: &'p str,
) -> Option<(&'p str, &'e T, Option<&'p str>)> {
    let shorter = path.rmatch_indices('.').map(|(dot, _)| (&path[..dot], Some(&path[dot + 1..])));
    std::iter::once((path, None)).chain(shorter).find_map(|(name, rest)| Some((name, entries.get(name)?, rest)))
}

/// A value that a source writes at one place of a setting, as
/// [`Cascade::writes_at`] lists them.
#[derive(Debug, Clone, PartialEq)]
pub struct WriteAt<O> {
    /// The value at the place, as written. A path to a file ([`Mark::Path`])
    /// is not resolved.
    pub value: Value,
    /// The origin of the value.
    pub origin: O,
    /// Whether this value is the value in effect at the place, by the rule of
    /// the ranks.
    pub in_effect: bool,
}

/// The place decided whole that contains a given place of a setting, as
/// [`Cascade::decided_at`] returns it.
#[derive(Debug, Clone, PartialEq)]
pub struct DecidedAt<O> {
    /// The number of names below the key that lead to the place decided
    /// whole: `0` for the key itself.
    pub depth: usize,
    /// The origin of the value that the cascade selects at the place by the
    /// rule of the ranks, or `None` when no source in effect writes the place:
    /// its value then comes from the feature's default, if there is one.
    pub origin: Option<O>,
}

/// Applies the rule of the ranks to `writes`, the values recorded for one key,
/// with `reach` for the rule between packages. The value is decided whole,
/// whatever the marks of the key. Returns `None` when `writes` is empty.
fn whole<O: CascadeOrigin>(writes: &[SettingValue<O>], reach: &Reach) -> Option<Written<Value, O>> {
    Written::decide(writes.iter().map(|write| (&write.value, &write.origin)), reach)
}

/// Returns whether `pattern`, the path of a mark
/// ([`KeyMark`](crate::core::settings::KeyMark)), matches the place `path`:
/// both have the same number of segments, and each segment of `pattern` is `*`
/// or the name at the same position in `path`.
pub(super) fn names(pattern: &str, path: &[String]) -> bool {
    let segments: Vec<&str> = pattern.split('.').collect();
    segments.len() == path.len() && segments.iter().zip(path).all(|(segment, name)| *segment == "*" || segment == name)
}

/// Returns whether the value at the place `path` is an entry that `false`
/// removes: the map that holds it has the mark
/// [`Mark::RemoveKeyWhenValueIsFalse`].
fn removable(decl: &SettingsDecl, path: &[String]) -> bool {
    path.split_last().is_some_and(|(_, map)| !map.is_empty() && decl.is_marked(map, Mark::RemoveKeyWhenValueIsFalse))
}

/// A value written for an entry that `false` removes, compared by its form
/// alone: `false`, or any other value. Where such an entry is combined key by
/// key, the rule of the ranks decides between the two forms before the keys
/// are combined.
// The source of the highest rank decides: `false` there removes the entry,
// and a map there combines the maps of every source, a lower `false` aside.
#[derive(Debug, Clone, Copy)]
struct EntryForm<'v>(&'v Value);

impl EntryForm<'_> {
    /// Whether the value removes the entry.
    fn removes(self) -> bool {
        *self.0 == Value::Bool(false)
    }
}

impl PartialEq for EntryForm<'_> {
    fn eq(&self, other: &EntryForm<'_>) -> bool {
        self.removes() == other.removes()
    }
}

/// Returns whether the value at the position `at` of `writes` wins over the
/// value at `other`: its rank is higher, or, within one rank, its package wins
/// over the other's ([`wins_over`]), or it is written later in a rank whose
/// sources are not packages.
fn outranks<O: CascadeOrigin>(writes: &[(&Value, &O)], at: usize, other: usize, reach: &Reach) -> bool {
    let (origin, below) = (writes[at].1, writes[other].1);
    match origin.rank().cmp(&below.rank()) {
        Ordering::Equal if origin.peer().is_none() && below.peer().is_none() => at > other,
        Ordering::Equal => wins_over(reach, origin, below),
        order => order.is_gt(),
    }
}

/// The values written at a place combined key by key that make its value, as
/// [`select`] returns them.
struct Selected {
    /// The positions of the values, in increasing order: maps, whose
    /// combination is the value at the place, or one value of another type,
    /// which is the value at the place.
    writes: Vec<usize>,
    /// Whether the maps are combined over the default entries of the place:
    /// `false` where a value of another type is written, which replaces these
    /// entries.
    over_defaults: bool,
    /// Whether peers disagree on the form: one writes a value that is not a
    /// map, and another a different value. The first value written among those
    /// of the peers is then the one selected.
    disagree: bool,
}

/// Selects among `writes`, the values written at a place combined key by key
/// and admitted there, those that make the value at the place, by the rule that
/// [`Mark::MergeObjectKeyValues`] states for a place that admits values of
/// other types beside a map. Where every value is a map, all are selected.
// A map and a value of another type written by its peer disagree. A source
// above both settles the disagreement and replaces both; a source above the
// other value alone leaves the map in effect beside its own.
fn select<O: CascadeOrigin>(writes: &[(&Value, &O)], reach: &Reach) -> Selected {
    let other_type = |at: &usize| !writes[*at].0.is_object();
    let others: Vec<usize> = (0..writes.len()).filter(other_type).collect();
    if let Some((first, disagreeing)) = decide_at(writes, reach) {
        if other_type(&first) || disagreeing.iter().any(other_type) {
            return Selected { writes: vec![first], over_defaults: false, disagree: !disagreeing.is_empty() };
        }
    }
    // Whether the map at `map` stays in effect beside the replaced value at `other`:
    // it is itself above that value, or a source that is above that value is not
    // above the map.
    let kept = |map: usize, other: usize| {
        (0..writes.len()).any(|at| outranks(writes, at, other, reach) && !outranks(writes, at, map, reach))
    };
    let maps = (0..writes.len()).filter(|at| !other_type(at) && others.iter().all(|other| kept(*at, *other))).collect();
    Selected { writes: maps, over_defaults: others.is_empty(), disagree: false }
}

/// Returns whether `value` may be written at the place `path`, combined key by
/// key in `decl`: it is a map, or it has another type that the schema of the
/// place admits ([`SettingsDecl::other_types_at`]).
fn admitted(decl: &SettingsDecl, path: &[String], value: &Value) -> bool {
    value.is_object() || decl.other_types_at(path).iter().any(|kind| kind.admits(value))
}

/// The values written at one place, each with its origin, in the order
/// written.
type Writes<'w, O> = Vec<(&'w Value, &'w O)>;

/// The result of combining the values written at one place: the value, its
/// origin, and the origins of the keys below it. For a value combined key by
/// key, the origin is the one of the highest rank among the values combined.
struct Combined<O> {
    value: Value,
    origin: O,
    below: EntryOrigins<O>,
}

/// Combines the values written for the keys of one feature, by the marks of
/// the feature's settings declaration and by the entries in force
/// ([`SettingsDecl::entry_in_force`]).
struct Combiner<'c> {
    feature: &'c str,
    decl: &'c SettingsDecl,
    reach: &'c Reach,
}

/// The problems and the warnings found while combining values.
struct Found<O> {
    problems: Vec<Problem<O>>,
    warnings: Vec<Warning<O>>,
}

impl<O> Default for Found<O> {
    fn default() -> Found<O> {
        Found { problems: Vec::new(), warnings: Vec::new() }
    }
}

impl Combiner<'_> {
    /// Returns the place `path` as messages refer to it: the name of the
    /// feature and the names of `path`, joined by `.`.
    fn dotted(&self, path: &[String]) -> String {
        format!("{}.{}", self.feature, path.join("."))
    }

    /// Combines `writes`, the values written at the place `path`, and returns
    /// the result, or `None` when no source writes the place. `default` is the
    /// value of the feature's default at the place, if there is one. Adds the
    /// problems and the warnings found to `found`.
    ///
    /// Where the place has the mark [`Mark::MergeObjectKeyValues`], the maps
    /// that [`select`] returns are combined key by key: each key is combined by a
    /// recursive call, with the default entries of the place as the lowest
    /// source unless a value of another type replaces them. Where `select`
    /// returns a value of another type, the place is decided whole by this
    /// value. When the place is also an entry that `false` removes
    /// ([`removable`]), the rule of the ranks first decides between `false` and
    /// the other values ([`EntryForm`]): the result is `false` when the value it
    /// selects is `false`, and otherwise the values written `false` are left
    /// out before the selection. Elsewhere, the method decides the value whole
    /// by the rule of the ranks, and applies to it the marks that change a value
    /// ([`apply_marks`](Combiner::apply_marks)). Under an entry in force, the
    /// method removes each key that is not declared in the entry, with a
    /// warning at the origin of the value that writes the key.
    ///
    /// The problems are the values of peers that differ (for an entry that
    /// `false` removes, one writing `false` and another not), and a value of a
    /// type that a place combined key by key does not admit ([`admitted`]).
    // A value decided whole is never merged below, so that it comes from one
    // source, which a problem can name.
    fn combine<O: CascadeOrigin>(
        &self,
        path: &mut Vec<String>,
        writes: Writes<'_, O>,
        default: Option<&Value>,
        found: &mut Found<O>,
    ) -> Option<Combined<O>> {
        let entry = self.decl.entry_in_force(&path.join("."));
        if !self.decl.is_marked(path, Mark::MergeObjectKeyValues) {
            let written = Written::decide(writes, self.reach)?;
            let what = format!("‘{}’", self.dotted(path));
            found.problems.extend(written.disagreement(&what, shown, true));
            let mut value = written.value;
            if let (Some(entry), Value::Object(map)) = (entry, &mut value) {
                map.retain(|name, _| {
                    let declared = entry.keys().contains(name);
                    if !declared {
                        found.warnings.push(self.undeclared(path, name, &written.origin));
                    }
                    declared
                });
            }
            self.apply_marks(path, &mut value);
            return Some(Combined { value, origin: written.origin, below: EntryOrigins::default() });
        }
        let mut ranked = writes;
        if removable(self.decl, path) {
            let forms: Vec<(EntryForm<'_>, &O)> =
                ranked.iter().map(|(value, origin)| (EntryForm(value), *origin)).collect();
            let decided = Written::decide(forms.iter().map(|(form, origin)| (form, *origin)), self.reach)?;
            let what = format!("‘{}’", self.dotted(path));
            found.problems.extend(decided.disagreement(&what, |form| shown(form.0), true));
            if decided.value.removes() {
                return Some(Combined { value: Value::Bool(false), origin: decided.origin, below: EntryOrigins::default() });
            }
            ranked.retain(|(value, _)| !EntryForm(value).removes());
        }
        ranked.sort_by_key(|(_, origin)| origin.rank());
        let highest = ranked.last()?.1;
        ranked.retain(|(value, origin)| {
            let admitted = admitted(self.decl, path, value);
            if !admitted {
                found.problems.push(Problem { origin: Some((*origin).clone()), detail: self.not_admitted(path) });
            }
            admitted
        });
        let selected = select(&ranked, self.reach);
        if selected.disagree {
            let what = format!("‘{}’", self.dotted(path));
            let decided = Written::decide(ranked.iter().copied(), self.reach);
            found.problems.extend(decided.and_then(|decided| decided.disagreement(&what, shown, true)));
        }
        let ranked: Writes<'_, O> = selected.writes.iter().map(|at| ranked[*at]).collect();
        let origin = ranked.last().map_or(highest, |(_, origin)| *origin).clone();
        if let Some((other, _)) = ranked.first().filter(|(value, _)| !value.is_object()) {
            let mut value = (*other).clone();
            self.apply_marks(path, &mut value);
            return Some(Combined { value, origin, below: EntryOrigins::default() });
        }
        let by_name = self.decl.is_marked(path, Mark::SortObjectKeys);
        let defaults = match default {
            _ if !selected.over_defaults => None,
            Some(Value::Object(entries)) => Some(entries),
            // A default of another type, which the maps written replace.
            Some(other) if admitted(self.decl, path, other) => None,
            _ => self
                .decl
                .marks()
                .iter()
                .filter(|marks| marks.has(Mark::MergeObjectKeyValues) && names(&marks.path, path))
                .find_map(|marks| self.decl.default_entries(&marks.path)),
        };
        // Each key: its name, the feature's default, and what the sources wrote.
        let mut entries: Vec<(String, Option<&Value>, Writes<'_, O>)> = defaults
            .into_iter()
            .flatten()
            .map(|(name, value)| (name.clone(), Some(value), Vec::new()))
            .collect();
        if by_name {
            entries.sort_by(|(a, _, _), (b, _, _)| a.cmp(b));
        }
        for (value, origin) in &ranked {
            let Value::Object(map) = value else { continue };
            let mut written: Vec<(&String, &Value)> = map.iter().collect();
            if by_name {
                written.sort_by_key(|(name, _)| *name);
            }
            for (name, value) in written {
                if entry.is_some_and(|entry| !entry.keys().contains(name)) {
                    found.warnings.push(self.undeclared(path, name, origin));
                    continue;
                }
                let at = match entries.iter().position(|(entry, _, _)| entry == name) {
                    Some(at) => at,
                    None => {
                        entries.push((name.clone(), None, Vec::new()));
                        entries.len() - 1
                    }
                };
                entries[at].2.push((value, *origin));
            }
        }
        let remove_false = self.decl.is_marked(path, Mark::RemoveKeyWhenValueIsFalse);
        let mut value = Map::new();
        let mut below = EntryOrigins::default();
        for (name, default, writes) in entries {
            path.push(name.clone());
            let in_force = match self.combine(path, writes, default, found) {
                Some(combined) => {
                    below.entry_origins.insert(name.clone(), combined.origin);
                    if !combined.below.is_empty() {
                        below.below.insert(name.clone(), combined.below);
                    }
                    combined.value
                }
                None => {
                    let mut value = default.cloned().unwrap_or(Value::Null);
                    self.apply_marks(path, &mut value);
                    value
                }
            };
            let to_default = in_force.is_null() && self.decl.is_marked(path, Mark::SetToDefaultWithNull);
            path.pop();
            if !to_default && !(remove_false && in_force == Value::Bool(false)) {
                value.insert(name, in_force);
            }
        }
        Some(Combined { value: Value::Object(value), origin, below })
    }

    /// Returns the message for a value of a type that the place `path`,
    /// combined key by key, does not admit ([`admitted`]).
    fn not_admitted(&self, path: &[String]) -> String {
        let types = self.decl.other_types_at(path);
        let others: Vec<&str> = types.into_iter().map(type_in_words).collect();
        let others = if others.is_empty() { String::new() } else { format!("{} or ", others.join(", ")) };
        format!("The value of ‘{}’ must be {others}a map", self.dotted(path))
    }

    /// Returns the warning for the key `name`, written at `origin` under the
    /// entry in force at `path`, in which this key is not declared.
    fn undeclared<O: CascadeOrigin>(&self, path: &[String], name: &str, origin: &O) -> Warning<O> {
        let detail = format!("Unknown setting ‘{name}’ in ‘{}’", self.dotted(path));
        Warning { kind: WarningKind::UndeclaredKey, problem: Problem { origin: Some(origin.clone()), detail } }
    }

    /// Applies to `value`, the value decided whole at the place `path`, the
    /// marks that change a value, at every depth. Removes each key of a map
    /// whose value is `false` when the map has the mark
    /// [`Mark::RemoveKeyWhenValueIsFalse`], removes each key of a map whose
    /// value is `null` and has the mark [`Mark::SetToDefaultWithNull`], and
    /// puts the keys of each map with the mark [`Mark::SortObjectKeys`] in the
    /// order of their names.
    fn apply_marks(&self, path: &mut Vec<String>, value: &mut Value) {
        match value {
            Value::Object(map) => {
                let remove_false = self.decl.is_marked(path, Mark::RemoveKeyWhenValueIsFalse);
                map.retain(|name, item| {
                    path.push(name.clone());
                    self.apply_marks(path, item);
                    let to_default = item.is_null() && self.decl.is_marked(path, Mark::SetToDefaultWithNull);
                    path.pop();
                    !to_default && !(remove_false && *item == Value::Bool(false))
                });
                if self.decl.is_marked(path, Mark::SortObjectKeys) {
                    sort_keys(map);
                }
            }
            Value::Array(items) => {
                for (at, item) in items.iter_mut().enumerate() {
                    path.push(at.to_string());
                    self.apply_marks(path, item);
                    path.pop();
                }
            }
            _ => {}
        }
    }
}

/// Resolves each path to a file ([`Mark::Path`]) in `combined`, the value in
/// effect of the key `key` of the feature whose settings declaration is `decl`,
/// with the origin of the value ([`CascadeOrigin::resolve_path`]): each text
/// once, in each value that a mark applies to by its type
/// ([`KeyMark::applies_to`]). Adds to `problems` a problem at the origin for
/// each path for which `resolve_path` returns an error. In a value combined key
/// by key, the function resolves each key with its own origin, and leaves
/// unchanged the values of the feature's default, which no source writes.
// Paths are resolved here, where the origin of each value is known, so that one
// rule serves every feature and a path written in a file is relative to the
// file's folder.
fn resolve_paths<O: CascadeOrigin>(
    decl: &SettingsDecl,
    key: &str,
    combined: &mut KeyInEffect<O>,
    problems: &mut Vec<Problem<O>>,
) {
    let marked: Vec<&KeyMark> = decl.marks().iter().filter(|mark| mark.has(Mark::Path)).collect();
    let mut done: Vec<&str> = Vec::new();
    for mark in &marked {
        let mut segments = mark.path.split('.');
        if segments.next() != Some(key) || done.contains(&mark.path.as_str()) {
            continue;
        }
        done.push(&mark.path);
        let at_path: Vec<&KeyMark> = marked.iter().filter(|other| other.path == mark.path).copied().collect();
        let below: Vec<&str> = segments.collect();
        let mut path = vec![key.to_string()];
        let origins = (&combined.entry_origins, &combined.below);
        let at = Place { segments: &below, marks: Some(&at_path) };
        resolve_in(decl, &mut path, &mut combined.value, at, &combined.origin, origins, problems);
    }
}

/// The places of the paths to files below a value: the segments of their
/// path below the value, and the marks at that path.
#[derive(Clone, Copy)]
struct Place<'p> {
    segments: &'p [&'p str],
    /// The marks at the path, which apply to a value there by its type; `None`
    /// once the value at the path, a map combined key by key, has been found to
    /// be of a type a mark applies to, so that every text inside each of its
    /// entries is a path.
    marks: Option<&'p [&'p KeyMark]>,
}

/// Resolves the paths to files in `value`, the value at the place `path`
/// written at `origin`, at the places `at` below `path` ([`resolve_at`]).
/// Where `path` is combined key by key and `value` is a map, the function
/// resolves each key with its own origin, taken from `origins`, and leaves
/// unchanged a key that no source writes; a value of another type there is
/// decided whole, and is resolved with `origin`. At the marked path itself, a map combined key by key is
/// checked against the marks as a whole ([`KeyMark::applies_to`]): where no
/// mark applies to the map, nothing in it is resolved, and where one does,
/// every text in each of its entries is a path. Adds to `problems` a problem
/// for each path for which [`CascadeOrigin::resolve_path`] returns an error.
fn resolve_in<O: CascadeOrigin>(
    decl: &SettingsDecl,
    path: &mut Vec<String>,
    value: &mut Value,
    at: Place<'_>,
    origin: &O,
    origins: (&BTreeMap<String, O>, &BTreeMap<String, EntryOrigins<O>>),
    problems: &mut Vec<Problem<O>>,
) {
    if !decl.is_marked(path, Mark::MergeObjectKeyValues) || !value.is_object() {
        resolve_at(value, at, origin, problems);
        return;
    }
    // At the marked path, the mark applies by the type of the whole map, not of
    // its entries.
    let mut at = at;
    if let (true, Some(marks)) = (at.segments.is_empty(), at.marks) {
        if !marks.iter().any(|mark| mark.applies_to(value)) {
            return;
        }
        at.marks = None;
    }
    let Value::Object(map) = value else { return };
    let none = EntryOrigins::default();
    for (name, entry) in map.iter_mut() {
        let Some(entry_origin) = origins.0.get(name) else { continue };
        let rest = match at.segments.split_first() {
            None => at.segments,
            Some((first, rest)) if *first == "*" || first == name => rest,
            Some(_) => continue,
        };
        let below = origins.1.get(name).unwrap_or(&none);
        path.push(name.clone());
        let at = Place { segments: rest, ..at };
        resolve_in(decl, path, entry, at, entry_origin, (&below.entry_origins, &below.below), problems);
        path.pop();
    }
}

/// Resolves the paths to files in `value` at the places `at` below it, in
/// each value there that a mark of `at` applies to ([`texts_at`]), or in all of
/// `value` where `at` holds no marks, with `origin`. When
/// [`CascadeOrigin::resolve_path`] returns an error for a path, the function
/// leaves the path as written and adds to `problems` a problem at `origin`
/// with the error message.
fn resolve_at<O: CascadeOrigin>(value: &mut Value, at: Place<'_>, origin: &O, problems: &mut Vec<Problem<O>>) {
    let mut visit = |text: &mut String| match origin.resolve_path(text) {
        Ok(Some(resolved)) => *text = resolved,
        Ok(None) => {}
        Err(detail) => problems.push(Problem { origin: Some(origin.clone()), detail }),
    };
    match at.marks {
        Some(marks) => texts_at(value, at.segments, marks, &mut visit),
        None => texts_in(value, &mut visit),
    }
}

/// Returns the value at `path` inside `value`, if there is one. `path`
/// contains the names of the keys, outermost first, and the positions of list
/// items.
fn value_at<'v>(value: &'v Value, path: &[&str]) -> Option<&'v Value> {
    path.iter().try_fold(value, |value, name| match value {
        Value::Object(map) => map.get(*name),
        Value::Array(items) => items.get(name.parse::<usize>().ok()?),
        _ => None,
    })
}

/// Returns the first factory among `factories` that contains the feature
/// `feature`, if there is one.
fn holder<'f>(factories: &[&'f PackageFactory], feature: &str) -> Option<&'f PackageFactory> {
    factories.iter().copied().find(|factory| factory.features().iter().any(|entry| entry.name == feature))
}

/// Returns the settings declaration of the feature `feature` among
/// `factories`, extended with the entries in force
/// ([`SettingsDecl::with_entries`]). Returns `None` when no factory contains
/// the feature, or when the feature has no settings declaration.
///
/// The entries in force are the entries of the feature's settings that are
/// declared in the other features of `factories` ([`EntryDecl`]), except those
/// declared in a feature for which `off` returns `true`. The function leaves
/// out a declaration at a place that is not opened in the feature's settings
/// declaration, and of two declarations of the same entry, it keeps the first
/// one; [`Cascade::read`] reports both cases as problems.
///
/// The cascade combines and reads the settings of a feature with this
/// declaration, with an `off` that returns whether a feature is switched off
/// in the cascade. A host that describes the settings of the packages in use,
/// for instance in a JSON Schema of the front matter, can pass an `off` that
/// returns `false` for every feature.
pub fn declaration_in_force<'f>(
    factories: &[&'f PackageFactory],
    feature: &str,
    off: impl Fn(&str) -> bool,
) -> Option<Cow<'f, SettingsDecl>> {
    entries_in_force(factories, feature, off, &mut Vec::new())
}

/// Same as [`declaration_in_force`], but also adds to `problems` a message for
/// each faulty declaration of an entry: an entry declared in two features, and
/// an entry declared at a place that is not opened in the owner's settings
/// declaration ([`SettingsDecl::open_entries`]).
fn entries_in_force<'f>(
    factories: &[&'f PackageFactory],
    feature: &str,
    off: impl Fn(&str) -> bool,
    problems: &mut Vec<String>,
) -> Option<Cow<'f, SettingsDecl>> {
    let owner = holder(factories, feature)?.settings(feature)?;
    let mut declared: Vec<(&Name, &str, &EntryDecl)> = Vec::new();
    for factory in factories {
        for entry in factory.features() {
            let Some(decl) = &entry.settings else { continue };
            if off(&entry.name) {
                continue;
            }
            for declaration in decl.entries().iter().filter(|declaration| declaration.owner().as_str() == feature) {
                let path = declaration.path();
                if !owner.opens(path) {
                    problems.push(format!(
                        "Misconfigured feature ‘{}’: the feature ‘{feature}’ does not allow other features to \
                         declare an entry at ‘{feature}.{path}’",
                        entry.name
                    ));
                    continue;
                }
                let label = declaration.label();
                match declared.iter().find(|(_, _, other)| other.path() == path) {
                    Some((package, other, _)) if *package == factory.name() => problems.push(format!(
                        "Duplicate {label} (features ‘{other}’ and ‘{}’ of the package ‘{package}’)",
                        entry.name
                    )),
                    Some((package, _, _)) => problems.push(format!(
                        "Duplicate {label} (packages ‘{package}’ and ‘{}’)",
                        factory.name()
                    )),
                    None => declared.push((factory.name(), entry.name.as_str(), declaration)),
                }
            }
        }
    }
    if declared.is_empty() {
        return Some(Cow::Borrowed(owner));
    }
    Some(Cow::Owned(owner.with_entries(declared.into_iter().map(|(_, _, declaration)| declaration))))
}

/// Returns `kind` as a message refers to a value of this type.
fn type_in_words(kind: ValueType) -> &'static str {
    match kind {
        ValueType::Null => "‘null’",
        ValueType::Boolean => "a truth value",
        ValueType::Object => "a map",
        ValueType::Array => "a list",
        ValueType::Number => "a number",
        ValueType::Integer => "a whole number",
        ValueType::String => "a text",
    }
}

/// Returns `value` as a message shows it: its one-line JSON form, in quotation
/// marks.
fn shown(value: &Value) -> String {
    format!("‘{value}’")
}

impl<O: CascadeOrigin> Cascade<O> {
    /// Returns an empty cascade in which no package reaches another. Any two
    /// packages of the same rank are then peers. Use
    /// [`with_reach`](Cascade::with_reach) to give the packages that each
    /// package reaches.
    pub fn new() -> Cascade<O> {
        Cascade::default()
    }

    /// Returns an empty cascade in which the packages reach one another as
    /// given in `reach`. A package wins over the packages that it reaches, for
    /// every setting that both write (see [the rule between
    /// packages](self#the-rule-between-packages)).
    pub fn with_reach(reach: Reach) -> Cascade<O> {
        Cascade { reach, ..Cascade::default() }
    }

    /// Records `value` for the key `key` of the feature `feature`, written at
    /// `origin`.
    ///
    /// The cascade keeps every value recorded. When the settings are read, the
    /// cascade selects the value in effect by the rule of the ranks, and
    /// [`read`](Cascade::read) reports peers that write different values.
    /// Recording a key does not switch the feature on
    /// ([`switch_on`](Cascade::switch_on)).
    pub fn set(&mut self, feature: &str, key: &str, value: Value, origin: O) {
        let values = self.features.entry(feature.to_string()).or_default();
        values.written.push(origin.clone());
        values.keys.entry(key.to_string()).or_default().push(SettingValue { value, origin });
    }

    /// Records that the source of `origin` switches the feature `feature` off.
    ///
    /// The cascade applies the rule of the ranks to the sources that switch the
    /// feature off or on. While the feature is off, none of its keys is read,
    /// including the keys that the same source records with
    /// [`set`](Cascade::set).
    pub fn switch_off(&mut self, feature: &str, origin: O) {
        self.switch(feature, true, origin);
    }

    /// Records that the source of `origin` switches the feature `feature` on.
    ///
    /// The cascade applies the rule of the ranks to the sources that switch
    /// the feature off or on. Call this method for each source that writes
    /// settings for the feature without switching it off: the source can then
    /// switch on a feature that a source of a lower rank switches off.
    pub fn switch_on(&mut self, feature: &str, origin: O) {
        self.switch(feature, false, origin);
    }

    /// Records that `origin` switches the feature `feature` off (`off` is
    /// `true`) or on (`off` is `false`).
    fn switch(&mut self, feature: &str, off: bool, origin: O) {
        let values = self.features.entry(feature.to_string()).or_default();
        values.written.push(origin.clone());
        values.off.push((off, origin));
    }

    /// Records `value` for the parsing setting `key` ([`FlmParsing`]), written
    /// at `origin`. The cascade applies the rule of the ranks to each parsing
    /// setting separately ([`parsing`](Cascade::parsing)).
    pub fn set_parsing(&mut self, key: &str, value: Value, origin: O) {
        self.parsing.entry(key.to_string()).or_default().push((value, origin));
    }

    /// Records `fields`, the fields that a package writes for the workflow
    /// `workflow`. Each item of `fields` contains the name of a field, its
    /// value and its origin.
    ///
    /// The cascade applies the rule between packages to each field, and
    /// [`read`](Cascade::read) reports peers that write different values. When
    /// `fields` is empty, the workflow is recorded without fields, so that
    /// [`workflows`](Cascade::workflows) returns it. Use this for a package
    /// that gives the workflow settings only.
    pub fn add_workflow_fields(&mut self, workflow: &str, fields: impl IntoIterator<Item = (String, Value, O)>) {
        let written = self.workflow_fields.entry(workflow.to_string()).or_default();
        for (field, value, origin) in fields {
            written.entry(field).or_default().push((value, origin));
        }
    }

    /// Returns the value in effect of the key `key` of the feature `feature`,
    /// with its origin, or `None` if no source writes the key.
    ///
    /// The method decides the value whole, even for a key with the mark
    /// [`Mark::MergeObjectKeyValues`], since the marks are part of the
    /// feature's settings declaration, which this method does not have. Use
    /// [`in_effect`](Cascade::in_effect) for the values combined according to
    /// the marks.
    /// When peers write different values, the method returns the first value
    /// written.
    pub fn value(&self, feature: &str, key: &str) -> Option<SettingValue<O>> {
        let written = whole(self.features.get(feature)?.keys.get(key)?, &self.reach)?;
        Some(SettingValue { value: written.value, origin: written.origin })
    }

    /// Returns the origin of the switch that turns the feature `feature` off,
    /// or `None` if the feature is not switched off. The method applies the
    /// rule of the ranks to the sources that switch the feature (see
    /// [Switching a feature off](self#switching-a-feature-off)).
    pub fn switched_off(&self, feature: &str) -> Option<O> {
        let off = self.decide(&self.features.get(feature)?.off)?;
        if off.value { Some(off.origin) } else { None }
    }

    /// Returns the value in effect of the field `field` of the workflow
    /// `workflow`, with its origin, or `None` if no package writes the field.
    /// When peers write different values, the method returns the first value
    /// written.
    pub fn workflow_field(&self, workflow: &str, field: &str) -> Option<SettingValue<O>> {
        let writes = self.workflow_fields.get(workflow)?.get(field)?;
        let written = self.decide(writes)?;
        Some(SettingValue { value: written.value, origin: written.origin })
    }

    /// Returns the fields in effect of each workflow that a package writes, by
    /// the name of the workflow. Each field is returned with its name, its
    /// value and its origin. A workflow to which a package gives settings only
    /// has no fields.
    ///
    /// The host converts the fields of each workflow with [`workflow_def`],
    /// and gives the result to the registry with
    /// [`RegistryBuilder::workflow_fields`](crate::core::registry::RegistryBuilder::workflow_fields),
    /// once per workflow.
    pub fn workflows(&self) -> BTreeMap<String, Vec<(String, SettingValue<O>)>> {
        self.workflow_fields
            .keys()
            .map(|workflow| {
                let fields = self.workflow_fields[workflow]
                    .keys()
                    .filter_map(|field| Some((field.clone(), self.workflow_field(workflow, field)?)))
                    .collect();
                (workflow.clone(), fields)
            })
            .collect()
    }

    /// Returns the settings declaration of the feature `feature` among
    /// `factories`, extended with the entries in force
    /// ([`declaration_in_force`]). An entry declared in a feature that this
    /// cascade switches off is not in force. Adds to `problems` a message for
    /// each faulty declaration of an entry.
    fn declaration<'f>(
        &self,
        factories: &[&'f PackageFactory],
        feature: &str,
        problems: &mut Vec<String>,
    ) -> Option<Cow<'f, SettingsDecl>> {
        entries_in_force(factories, feature, |name| self.switched_off(name).is_some(), problems)
    }

    /// Applies the rule of the ranks to `writes`, with the [`Reach`] of this
    /// cascade ([`Written::decide`]).
    fn decide<T: PartialEq + Clone>(&self, writes: &[(T, O)]) -> Option<Written<T, O>> {
        Written::decide(writes.iter().map(|(value, origin)| (value, origin)), &self.reach)
    }

    /// Returns the parsing settings ([`FlmParsing`]). Each parsing setting that
    /// a source writes has the value that the method selects by the rule of the
    /// ranks, and the other parsing settings have their defaults. A key that is
    /// not a field of [`FlmParsing`] is ignored.
    ///
    /// # Errors
    ///
    /// Returns a [`Problem`] for each parsing setting for which peers write
    /// different values. Otherwise, returns one [`Problem`] without origin
    /// when a value cannot be read as the type of its parsing setting.
    pub fn parsing(&self) -> Result<FlmParsing, Vec<Problem<O>>> {
        let mut problems = Vec::new();
        let mut data = Map::new();
        for (key, writes) in &self.parsing {
            let Some(written) = self.decide(writes) else { continue };
            problems.extend(written.disagreement(&format!("‘parsing.{key}’"), shown, true));
            data.insert(key.clone(), written.value.clone());
        }
        if !problems.is_empty() {
            return Err(problems);
        }
        serde_json::from_value(Value::Object(data)).map_err(|error| {
            vec![Problem { origin: None, detail: format!("Invalid value for a parsing setting: {error}") }]
        })
    }

    /// Returns the value in effect of each parsing setting that a source
    /// writes, by the name of the setting, with its origin. This is the value
    /// that [`parsing`](Cascade::parsing) reads. When peers write different
    /// values, the value in effect is the first value written. A parsing
    /// setting that no source writes is absent.
    pub fn parsing_in_effect(&self) -> BTreeMap<String, SettingValue<O>> {
        self.parsing
            .iter()
            .filter_map(|(key, writes)| {
                let written = self.decide(writes)?;
                Some((key.clone(), SettingValue { value: written.value, origin: written.origin }))
            })
            .collect()
    }

    /// Returns the settings in effect of the features of the package factories
    /// `factories`, by the name of the feature.
    ///
    /// For each feature that a source writes and that belongs to one of the
    /// factories, the result contains the origin of the switch that turns the
    /// feature off, if the feature is switched off, and the value in effect of
    /// each key written, with its origin ([`FeatureInEffect`]). The method
    /// combines the values as [`read`](Cascade::read) combines them: by the
    /// rule of the ranks, key by key where a value has the mark
    /// [`Mark::MergeObjectKeyValues`] in the feature's declaration, and with
    /// the paths to files resolved. These are the values that
    /// [`read`](Cascade::read) reads through the settings declarations.
    ///
    /// A host uses this method to show the value of each setting and its
    /// origin. The method reports no problem: a key that is not declared in the
    /// feature's settings declaration is listed like the other keys, and when
    /// peers write different values, the first value written is in effect.
    /// [`read`](Cascade::read) reports these problems. A feature that no
    /// factory contains is left out, and so are the keys of a feature that has
    /// no settings declaration.
    pub fn in_effect(&self, factories: &[&PackageFactory]) -> BTreeMap<String, FeatureInEffect<O>> {
        // The problems and the warnings are those `read` reports; they are not returned here.
        let mut found = Found::default();
        self.features
            .iter()
            .filter_map(|(feature, values)| {
                holder(factories, feature)?;
                let decl = self.declaration(factories, feature, &mut Vec::new());
                Some((feature.clone(), self.combine(feature, values, decl.as_deref(), &mut found)))
            })
            .collect()
    }

    /// Returns every value that a source writes at the place `path` below the
    /// key `key` of the feature `feature`, with its origin and whether it is
    /// the value in effect at this place ([`WriteAt`]). `path` contains the
    /// names of the keys below `key`, outermost first, and is empty for the key
    /// itself. The values are listed lowest rank first, and in the order
    /// written within a rank. A value of the key that contains no value at
    /// `path` is left out.
    ///
    /// `decl` is the settings declaration in force of the feature
    /// ([`declaration_in_force`], with an `off` that returns whether this
    /// cascade switches a feature off). It is `None` for a feature that has no
    /// settings declaration or that no factory contains. A host that lists the
    /// values at several places of one feature can compute the declaration
    /// once.
    ///
    /// The value in effect is determined as in
    /// [`in_effect`](Cascade::in_effect). Starting at the key, the method
    /// follows `path` through the places combined key by key, down to the first
    /// place decided whole ([`decided_at`](Cascade::decided_at)). At this
    /// place, the method selects one of the values written, by the rule of the
    /// ranks. This value is in effect at `path` if it contains a value at
    /// `path`. When peers write different values, the method selects the first
    /// value written.
    ///
    /// No value is in effect in the following cases:
    ///
    /// - at a place combined key by key, since its value is made of several
    ///   values written. There are two exceptions, which
    ///   [`decided_at`](Cascade::decided_at) states: a `false` that removes an
    ///   entry combined key by key, and a value of another type than a map that
    ///   is in effect at the place. This value is in effect at the place, and no
    ///   value is in effect at the places below it;
    /// - at a place that no source writes, where the feature's default is in
    ///   effect, and below a map that a higher value of another type replaces;
    /// - in a feature that is switched off, or when `decl` is `None`.
    pub fn writes_at(
        &self,
        decl: Option<&SettingsDecl>,
        feature: &str,
        key: &str,
        path: &[&str],
    ) -> Vec<WriteAt<O>> {
        let Some(writes) = self.features.get(feature).and_then(|values| values.keys.get(key)) else {
            return Vec::new();
        };
        let in_effect = match decl {
            Some(decl) if self.switched_off(feature).is_none() => self.write_in_effect(decl, key, path, writes),
            _ => None,
        };
        let mut found: Vec<(usize, Value)> = writes
            .iter()
            .enumerate()
            .filter_map(|(at, write)| Some((at, value_at(&write.value, path)?.clone())))
            .collect();
        found.sort_by_key(|(at, _)| writes[*at].origin.rank());
        found
            .into_iter()
            .map(|(at, value)| WriteAt { value, origin: writes[at].origin.clone(), in_effect: in_effect == Some(at) })
            .collect()
    }

    /// Returns the place decided whole that contains the place `path` below the
    /// key `key` of the feature `feature`. `path` and `decl` are as for
    /// [`writes_at`](Cascade::writes_at).
    ///
    /// Starting at the key, the method follows `path` through the places
    /// combined key by key. The first place that is not combined key by key is
    /// the place decided whole; the place `path` is this place or lies inside
    /// it. An entry combined key by key that `false` removes is decided whole
    /// too where the rule of the ranks selects `false` there (see [Values
    /// combined key by key](self#values-combined-key-by-key)), by this value.
    /// So is a place combined key by key whose schema admits values of other
    /// types beside a map, where such a value is in effect
    /// ([`Mark::MergeObjectKeyValues`]); below such a place, a source whose value
    /// this mark's rule replaces is left out.
    /// The result contains the depth of this place, and the origin of the value
    /// that the method selects there by the rule of the ranks ([`DecidedAt`]).
    /// There is no origin when none of these sources writes the place; its value
    /// then comes from the feature's default, if there is one. [`writes_at`](Cascade::writes_at) lists the
    /// values written at the place.
    ///
    /// Returns `None` when the place `path` and every place above it are
    /// combined key by key, when the feature is switched off, and when `decl`
    /// is `None`.
    pub fn decided_at(
        &self,
        decl: Option<&SettingsDecl>,
        feature: &str,
        key: &str,
        path: &[&str],
    ) -> Option<DecidedAt<O>> {
        let decl = decl.filter(|_| self.switched_off(feature).is_none())?;
        let writes = self.features.get(feature).and_then(|values| values.keys.get(key));
        let writes = writes.map(Vec::as_slice).unwrap_or_default();
        let (depth, decided) = self.decide_whole(decl, key, path, writes)?;
        Some(DecidedAt { depth, origin: decided.map(|(at, _)| writes[at].origin.clone()) })
    }

    /// Returns the position in `writes`, the values written for the key `key`
    /// of the feature whose settings declaration is `decl`, of the value in
    /// effect at `path` below the key, if there is one (see
    /// [`writes_at`](Cascade::writes_at)).
    fn write_in_effect(
        &self,
        decl: &SettingsDecl,
        key: &str,
        path: &[&str],
        writes: &[SettingValue<O>],
    ) -> Option<usize> {
        let (depth, (at, value)) = match self.decide_whole(decl, key, path, writes)? {
            (depth, Some(decided)) => (depth, decided),
            (_, None) => return None,
        };
        value_at(value, &path[depth..]).map(|_| at)
    }

    /// Finds the place decided whole that contains `path` below the key `key`
    /// ([`decided_at`](Cascade::decided_at)). `writes` are the values written
    /// for the key, and `decl` is the declaration in force of the feature.
    ///
    /// Returns the number of names of `path` that lead to the place decided
    /// whole. If a value written contains a value at this place, also returns
    /// the position in `writes` of the value that the method selects there by
    /// the rule of the ranks, with its value at this place. Returns `None` when
    /// the place `path` and every place above it are combined key by key.
    fn decide_whole<'w>(
        &self,
        decl: &SettingsDecl,
        key: &str,
        path: &[&str],
        writes: &'w [SettingValue<O>],
    ) -> Option<(usize, Option<(usize, &'w Value)>)> {
        let mut place = vec![key.to_string()];
        let mut level: Vec<(usize, &Value)> = writes.iter().enumerate().map(|(at, write)| (at, &write.value)).collect();
        while decl.is_marked(&place, Mark::MergeObjectKeyValues) {
            if removable(decl, &place) {
                // An entry that the deciding source removes is decided whole, by that `false`.
                let forms: Vec<(EntryForm<'_>, &O)> =
                    level.iter().map(|(at, value)| (EntryForm(value), &writes[*at].origin)).collect();
                let candidates: Vec<(&EntryForm<'_>, &O)> = forms.iter().map(|(form, origin)| (form, *origin)).collect();
                if let Some((first, _)) = decide_at(&candidates, &self.reach).filter(|(first, _)| forms[*first].0.removes()) {
                    return Some((place.len() - 1, Some(level[first])));
                }
                level.retain(|(_, value)| !EntryForm(value).removes());
            }
            level.retain(|(_, value)| admitted(decl, &place, value));
            let candidates: Vec<(&Value, &O)> = level.iter().map(|(at, value)| (*value, &writes[*at].origin)).collect();
            level = select(&candidates, &self.reach).writes.into_iter().map(|at| level[at]).collect();
            if let Some(other) = level.first().filter(|(_, value)| !value.is_object()) {
                return Some((place.len() - 1, Some(*other)));
            }
            let name = path.get(place.len() - 1)?;
            level = level.into_iter().filter_map(|(at, value)| Some((at, value.as_object()?.get(*name)?))).collect();
            place.push(name.to_string());
        }
        let candidates: Vec<(&Value, &O)> = level.iter().map(|(at, value)| (*value, &writes[*at].origin)).collect();
        let decided = decide_at(&candidates, &self.reach).map(|(first, _)| level[first]);
        Some((place.len() - 1, decided))
    }

    /// Returns the settings in effect of the feature `feature`, combined from
    /// `values`, the values recorded for the feature, with `decl`, its settings
    /// declaration in force. `decl` is `None` for a feature that has no
    /// settings declaration; the keys of the feature are then left out.
    ///
    /// The result contains the origin of the switch that turns the feature off,
    /// if the feature is switched off. For a feature that is not switched off,
    /// it contains the value in effect of each key, with its paths to files
    /// resolved. Adds to `found` the problems found:
    ///
    /// - peers that write different values for the switch of the feature, for
    ///   a key, or for a value below a key;
    /// - a value of a type that a place combined key by key does not admit;
    /// - a value from the settings of a workflow for a key that is not bound to
    ///   the render request.
    ///
    /// Also adds to `found` a warning for each key that is written under an
    /// entry in force and is not declared in this entry.
    fn combine(
        &self,
        feature: &str,
        values: &FeatureValues<O>,
        decl: Option<&SettingsDecl>,
        found: &mut Found<O>,
    ) -> FeatureInEffect<O> {
        let mut in_effect = FeatureInEffect { switched_off: None, keys: BTreeMap::new() };
        if let Some(off) = self.decide(&values.off) {
            let state = |off: &bool| String::from(if *off { "‘false’" } else { "settings" });
            found.problems.extend(off.disagreement(&format!("the feature ‘{feature}’"), state, true));
            // A feature switched off is absent: none of its keys is in effect, whatever
            // source wrote them.
            if off.value {
                in_effect.switched_off = Some(off.origin);
                return in_effect;
            }
        }
        let Some(decl) = decl else { return in_effect };
        for (key, writes) in &values.keys {
            for write in writes {
                if let (Some(workflow), Some(declared)) = (write.origin.workflow(), decl.key(key)) {
                    if declared.bind != Bind::Render {
                        found.problems.push(Problem {
                            origin: Some(write.origin.clone()),
                            detail: format!("Invalid setting ‘{feature}.{key}’ in the settings of the workflow ‘{workflow}’: a workflow may set only per-render settings"),
                        });
                    }
                }
            }
            let combiner = Combiner { feature, decl, reach: &self.reach };
            let mut path = vec![key.clone()];
            let written = writes.iter().map(|write| (&write.value, &write.origin)).collect();
            let Some(combined) = combiner.combine(&mut path, written, None, found) else { continue };
            // A setting whose value `null` gives it its default is left out, so that its
            // reader applies the default.
            if combined.value.is_null() && decl.is_marked(&path, Mark::SetToDefaultWithNull) {
                continue;
            }
            let mut combined = KeyInEffect {
                value: combined.value,
                origin: combined.origin,
                entry_origins: combined.below.entry_origins,
                below: combined.below.below,
            };
            resolve_paths(decl, key, &mut combined, &mut found.problems);
            in_effect.keys.insert(key.clone(), combined);
        }
        in_effect
    }

    /// Reads the combined settings through the settings declarations of the
    /// features of the package factories `factories`.
    ///
    /// Every feature of `factories` that has a settings declaration and is not
    /// switched off is read with its declaration ([`SettingsDecl::read`]): from
    /// the values in effect that [`in_effect`](Cascade::in_effect) returns for
    /// the feature, or from an empty map when no source writes settings for it.
    /// Every factory has an entry in [`ReadSettings::packages`], which contains
    /// the settings of each of its features that has a settings declaration.
    /// A feature that is switched off is recorded as switched off in the
    /// settings of its package ([`PackageSettings::switch_off`]). The option
    /// values of all features are collected in [`ReadSettings::document`] and
    /// [`ReadSettings::render`].
    ///
    /// The method also returns warnings, in [`ReadSettings::warnings`], or in
    /// [`ReadFailure::warnings`] when it finds problems:
    ///
    /// - one for each source that writes settings for a feature that no factory
    ///   contains ([`WarningKind::UnknownFeature`]);
    /// - one for each value that writes a key under an entry in force, when the
    ///   key is not declared in this entry ([`WarningKind::UndeclaredKey`]).
    ///
    /// # Errors
    ///
    /// Returns a [`ReadFailure`] with every problem found and with the
    /// warnings. Each problem is reported at the origin of the value at fault,
    /// when this origin is known. The problems are:
    ///
    /// - a key written for a feature that takes no settings;
    /// - peers that write different values for a key, for a value below a key,
    ///   for the switch of a feature, or for a field of a workflow;
    /// - at a place combined key by key ([`Mark::MergeObjectKeyValues`]), a value
    ///   that is neither a map nor of another type that the place admits;
    /// - a key that is not declared in the feature's settings declaration, and
    ///   a value that [`SettingsDecl::read`] cannot read;
    /// - a value from the settings of a workflow for a key that is not bound to
    ///   the render request ([`Bind::Render`]);
    /// - a path to a file for which [`CascadeOrigin::resolve_path`] returns an
    ///   error;
    /// - an entry declared in two features in use, and an entry declared at a
    ///   place that is not opened in the owner's settings declaration
    ///   ([`SettingsDecl::open_entries`]).
    ///
    /// The problems of the last item have no origin. A problem found when a
    /// feature for which nothing is written is read from an empty map has no
    /// origin either.
    pub fn read(&self, factories: &[&PackageFactory]) -> Result<ReadSettings<O>, ReadFailure<O>> {
        let mut read = ReadSettings::default();
        for factory in factories {
            read.packages.insert(factory.name().clone(), PackageSettings::new());
        }
        let mut problems = Vec::new();
        for (workflow, field, writes) in self
            .workflow_fields
            .iter()
            .flat_map(|(workflow, fields)| fields.iter().map(move |(field, writes)| (workflow, field, writes)))
        {
            let Some(written) = self.decide(writes) else { continue };
            let what = format!("the field ‘{field}’ of the workflow ‘{workflow}’");
            problems.extend(written.disagreement(&what, shown, false));
        }
        // The features written, combined: each one not switched off whose declaration
        // reads it, with its settings in effect and the first origin written for it.
        let mut written_features: BTreeMap<&str, (FeatureInEffect<O>, Option<O>)> = BTreeMap::new();
        for (feature, values) in &self.features {
            let first_origin = values
                .keys
                .values()
                .find_map(|writes| writes.first())
                .map(|write| write.origin.clone())
                .or(values.off.first().map(|(_, origin)| origin.clone()));
            let Some(factory) = holder(factories, feature) else {
                // Accepted and read by nothing, with one warning for each source that writes
                // it, at the first origin of that source, since the name may be misspelled.
                let mut firsts: Vec<&O> = Vec::new();
                for origin in &values.written {
                    if !firsts.iter().any(|first| same_source(*first, origin)) {
                        firsts.push(origin);
                    }
                }
                read.warnings.extend(firsts.into_iter().map(|origin| Warning {
                    kind: WarningKind::UnknownFeature,
                    problem: Problem {
                        origin: Some(origin.clone()),
                        detail: format!("Unknown feature ‘{feature}’: no package in use has this feature"),
                    },
                }));
                continue;
            };
            let decl = self.declaration(factories, feature, &mut Vec::new()).filter(|decl| decl.takes_settings());
            let mut found = Found::default();
            let in_effect = self.combine(feature, values, decl.as_deref(), &mut found);
            problems.extend(found.problems);
            read.warnings.extend(found.warnings);
            if in_effect.switched_off.is_some() {
                read.packages.entry(factory.name().clone()).or_default().switch_off(feature.as_str());
            } else if decl.is_some() {
                written_features.insert(feature.as_str(), (in_effect, first_origin));
            } else if !values.keys.is_empty() {
                problems.push(Problem {
                    origin: first_origin,
                    detail: format!("Invalid settings for feature ‘{feature}’: this feature takes no settings"),
                });
            }
        }
        // Every feature in use that declares settings and is not switched off is read: from
        // its settings in effect, or from the empty map when nothing is written under it.
        for factory in factories {
            let package = read.packages.entry(factory.name().clone()).or_default();
            for entry in factory.features() {
                if entry.settings.is_none() || package.is_off(&entry.name) {
                    continue;
                }
                let mut declared = Vec::new();
                let Some(decl) = self.declaration(factories, &entry.name, &mut declared) else { continue };
                problems.extend(declared.into_iter().map(|detail| Problem { origin: None, detail }));
                let (in_effect, first_origin) = match written_features.get(entry.name.as_str()) {
                    Some((in_effect, first_origin)) => (Some(in_effect), first_origin.as_ref()),
                    None => (None, None),
                };
                let data: Map<String, Value> = in_effect
                    .iter()
                    .flat_map(|in_effect| &in_effect.keys)
                    .map(|(key, combined)| (key.clone(), combined.value.clone()))
                    .collect();
                match decl.read(&data) {
                    Ok(settings) => {
                        read.document.merge_from(settings.document_options());
                        read.render.merge_from(settings.render_options());
                        package.insert(settings);
                    }
                    Err(errors) => problems.extend(errors.into_iter().map(|error| {
                        // At the key or the entry at fault when it is written, else at the
                        // first value written for the feature; nowhere when nothing is.
                        let at = error
                            .path
                            .strip_prefix(entry.name.as_str())
                            .and_then(|path| path.strip_prefix('.'))
                            .and_then(|path| first_name(&in_effect?.keys, path))
                            .map(|(_, combined, below)| combined.origin_at_dotted(below).clone());
                        Problem { origin: at.or_else(|| first_origin.cloned()), detail: error.detail }
                    })),
                }
            }
        }
        if problems.is_empty() { Ok(read) } else { Err(ReadFailure { errors: problems, warnings: read.warnings }) }
    }
}

/// Returns the fields `fields` of the workflow `name` as a [`WorkflowDef`], in
/// which the fields that `fields` does not contain are unset. Each item of
/// `fields` contains the name of a field and its value as a package writes it.
///
/// The fields `extends`, `outputs`, `demands`, `prefer` and `docs` are read,
/// and a field of any other name is ignored. The values are not checked: a
/// value of the wrong type is read as an empty value, and an item of a list
/// that is not a text is ignored.
///
/// The host calls this function with the fields in effect that
/// [`Cascade::workflows`] returns for the workflow, and gives the result to
/// the registry with
/// [`RegistryBuilder::workflow_fields`](crate::core::registry::RegistryBuilder::workflow_fields).
pub fn workflow_def<'v>(name: &str, fields: impl IntoIterator<Item = (&'v str, &'v Value)>) -> WorkflowDef {
    let mut def = WorkflowDef::new(name);
    let names = |value: &Value| -> Vec<String> {
        value.as_array().into_iter().flatten().filter_map(Value::as_str).map(str::to_string).collect()
    };
    for (field, value) in fields {
        match field {
            "extends" => def.extends = value.as_str().map(Into::into),
            "outputs" => def.outputs = names(value).into_iter().map(Into::into).collect(),
            "demands" => def.demands = names(value).into_iter().map(Into::into).collect(),
            "prefer" => def.prefer = names(value).into_iter().map(Into::into).collect(),
            // Through the builder, so that the cargo feature `docs` decides for
            // a text read from data as for one given in Rust.
            "docs" => def = def.docs(value.as_str().unwrap_or_default()),
            _ => {}
        }
    }
    def
}
