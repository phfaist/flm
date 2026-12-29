//! The viewer settings of the live preview: how the author wants the preview shown, kept in
//! the author's settings file ([`author_settings`]).
//!
//! The viewer settings concern the preview alone, never a document: the editor that a place
//! opens in, the theme of the tools page, whether the page scrolls to what changed, whether
//! the *Problems* tab opens when a build has errors, whether a text output wraps its long
//! lines, the edge and the sizes of the tools page's panel, the levels of the zoom of the
//! output, and the size of the tools page's controls. They hold across documents,
//! ports and browsers, which the browser's own storage would not. The file never affects a
//! build.
//!
//! **The file** is a JSON object, and the viewer settings are keys at its top level
//! ([`ViewerSettings`] lists them and their defaults):
//!
//! ```json
//! {
//!   "editor": "code",
//!   "editor_command": "myeditor --line {line} --column {column} {file}",
//!   "theme": "dark",
//!   "scroll_to_changes": true,
//!   "open_problems_on_errors": false,
//!   "wrap_lines": true,
//!   "panel_side": "right",
//!   "panel_width": 420,
//!   "panel_height": 300,
//!   "html_zoom": 125,
//!   "pdf_zoom": null,
//!   "controls_size": "normal"
//! }
//! ```
//!
//! A key left out has its default; a key that is not one of these is kept as it is and
//! otherwise ignored. A [`ViewerFile`] reads the file ([`ViewerFile::read`]) and changes it
//! ([`ViewerFile::change`]): a change writes the keys it names into the file as it is at that
//! moment, and keeps every other key, known or not. A file that cannot be read (it is not a
//! JSON object, or a known key has a value of the wrong kind or out of its range) is never
//! written: the defaults apply and every change is refused, with the reason, until the file
//! can be read. Without a file (no home folder), the settings live in memory.
//!
//! **The editor command** (`editor_command`) is an editor of the author's own: the command
//! that opens a file at a line and a column ([`EditorCommand`]); an empty one is no command.
//! A page never gives it: a change ([`ViewerFile::change`]) refuses it, since the page that
//! asks for a change shares its origin with the document's own scripts. A change that
//! chooses the editor command ([`CUSTOM`]) while there is none writes
//! [`PLACEHOLDER_COMMAND`], a command that opens nothing, for the author to replace by hand.
//!
//! **The viewer settings of a process** are one value, a [`SharedViewer`]. The program
//! creates this value when it starts, from the file ([`author_settings::path_in`] gives its
//! path from the home folder) or without one, and gives it to each preview server it runs
//! ([`Server::start`](super::server::Server::start)). Each server subscribes to the value
//! when it starts and unsubscribes when it stops. A change made through one server writes
//! the file once, and every subscribed server then sends the message `viewer` to its pages.
//! Two processes each read the file when they create their value, and neither sees the
//! other's changes until it reads the file again, at a change.

use std::fmt;
use std::ops::RangeInclusive;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard};

use serde_json::{Map, Value, json};

use super::editor::{CUSTOM, EditorCommand};
use crate::author_settings::{self, AuthorSettingsError};

/// The key of the editor command ([`ViewerSettings::editor_command`]), which a change never
/// sets.
pub const EDITOR_COMMAND: &str = "editor_command";

/// The editor command that a change choosing [`CUSTOM`] writes when there is none,
/// `echo {file}:{line}:{column}`: it opens nothing, and shows how a command is written.
pub const PLACEHOLDER_COMMAND: &str = "echo {file}:{line}:{column}";

/// The theme of the tools page ([`ViewerSettings::theme`]).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Theme {
    /// The system's: light or dark as the system is set (`"system"`).
    #[default]
    System,
    /// Light (`"light"`).
    Light,
    /// Dark (`"dark"`).
    Dark,
}

impl Theme {
    const NAMES: [(&'static str, Theme); 3] = [("system", Theme::System), ("light", Theme::Light), ("dark", Theme::Dark)];

    /// The theme's name in the file: `system`, `light` or `dark`.
    pub fn name(self) -> &'static str {
        Theme::NAMES.iter().find(|(_, theme)| *theme == self).map_or("system", |(name, _)| name)
    }
}

/// The edge of the tools page at which its panel is docked ([`ViewerSettings::panel_side`]).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum PanelSide {
    /// The right edge (`"right"`).
    #[default]
    Right,
    /// The bottom edge (`"bottom"`).
    Bottom,
}

impl PanelSide {
    const NAMES: [(&'static str, PanelSide); 2] = [("right", PanelSide::Right), ("bottom", PanelSide::Bottom)];

    /// The edge's name in the file: `right` or `bottom`.
    pub fn name(self) -> &'static str {
        PanelSide::NAMES.iter().find(|(_, side)| *side == self).map_or("right", |(name, _)| name)
    }
}

/// The size of the tools page's controls ([`ViewerSettings::controls_size`]): the status bar,
/// the panel's tab row and content, the lines above an output, the line shown in place of an
/// output, the Inspect card and the help browser, scaled together; never the output or the
/// panel's own size.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum ControlsSize {
    /// Small (`"small"`): 90% of the normal size.
    Small,
    /// Normal (`"normal"`).
    #[default]
    Normal,
    /// Large (`"large"`): 120% of the normal size.
    Large,
}

impl ControlsSize {
    const NAMES: [(&'static str, ControlsSize); 3] =
        [("small", ControlsSize::Small), ("normal", ControlsSize::Normal), ("large", ControlsSize::Large)];

    /// The size's name in the file: `small`, `normal` or `large`.
    pub fn name(self) -> &'static str {
        ControlsSize::NAMES.iter().find(|(_, size)| *size == self).map_or("normal", |(name, _)| name)
    }
}

/// The levels of the zoom that [`ViewerSettings::html_zoom`] and [`ViewerSettings::pdf_zoom`]
/// take, in whole percent: from 25% to 500%.
pub const ZOOM_PERCENTS: RangeInclusive<u32> = 25..=500;

/// The viewer settings: each key of the file, as read, or its default.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ViewerSettings {
    /// `editor`: the name of the editor a place opens in, one of
    /// [`EDITORS`](super::editor::EDITORS) or [`CUSTOM`] for the
    /// editor command; `None` (the default) for the editor that
    /// [`Editors::choose`](super::editor::Editors::choose) chooses.
    pub editor: Option<String>,
    /// `editor_command`: the command of an editor of the author's own ([`EditorCommand`]);
    /// `None` by default, and for an empty command.
    pub editor_command: Option<EditorCommand>,
    /// `theme`: the theme of the tools page; [`Theme::System`] by default.
    pub theme: Theme,
    /// `scroll_to_changes`: whether the page scrolls to what a build changed and flashes it;
    /// on by default.
    pub scroll_to_changes: bool,
    /// `open_problems_on_errors`: whether the tools page opens its panel on the *Problems*
    /// tab when a build has at least one error and the panel is closed; off by default.
    pub open_problems_on_errors: bool,
    /// `wrap_lines`: whether a text output wraps its long lines; on by default.
    pub wrap_lines: bool,
    /// `panel_side`: the edge at which the panel is docked; [`PanelSide::Right`] by default.
    pub panel_side: PanelSide,
    /// `panel_width`: the panel's width at the right edge, in pixels; `None` (the default)
    /// for the page's own.
    pub panel_width: Option<u32>,
    /// `panel_height`: the panel's height at the bottom edge, in pixels; `None` (the
    /// default) for the page's own.
    pub panel_height: Option<u32>,
    /// `html_zoom`: the level of the zoom of an HTML or a text output, in whole percent
    /// within [`ZOOM_PERCENTS`]; 100 by default.
    pub html_zoom: u32,
    /// `pdf_zoom`: the level of the zoom of a PDF output, in whole percent within
    /// [`ZOOM_PERCENTS`]; `None` (the default) for the level that fits the width of the PDF's
    /// first page in a view narrower than that page, else 100%.
    pub pdf_zoom: Option<u32>,
    /// `controls_size`: the size of the tools page's controls; [`ControlsSize::Normal`] by
    /// default.
    pub controls_size: ControlsSize,
}

impl Default for ViewerSettings {
    fn default() -> ViewerSettings {
        ViewerSettings {
            editor: None,
            editor_command: None,
            theme: Theme::System,
            scroll_to_changes: true,
            open_problems_on_errors: false,
            wrap_lines: true,
            panel_side: PanelSide::Right,
            panel_width: None,
            panel_height: None,
            html_zoom: 100,
            pdf_zoom: None,
            controls_size: ControlsSize::Normal,
        }
    }
}

/// The keys of the file, in the order the file and the pages list them.
const KEYS: [&str; 12] = [
    "editor",
    EDITOR_COMMAND,
    "theme",
    "scroll_to_changes",
    "open_problems_on_errors",
    "wrap_lines",
    "panel_side",
    "panel_width",
    "panel_height",
    "html_zoom",
    "pdf_zoom",
    "controls_size",
];

impl ViewerSettings {
    /// The settings that the JSON object `object` writes, each key left out at its default
    /// and every key that is not a viewer setting ignored.
    ///
    /// # Errors
    ///
    /// The reason, in one line, when a key of the settings has a value of the wrong kind or
    /// out of its range.
    pub fn of_json(object: &Map<String, Value>) -> Result<ViewerSettings, String> {
        let mut settings = ViewerSettings::default();
        for (key, value) in object {
            settings.set(key, value)?;
        }
        Ok(settings)
    }

    /// Sets the key `key` to `value`; a key that is not a viewer setting changes nothing.
    fn set(&mut self, key: &str, value: &Value) -> Result<(), String> {
        let written = match value {
            Value::String(text) => text.clone(),
            _ => value.to_string(),
        };
        let invalid = |accepted: &str| Err(format!("Invalid value ‘{written}’ of viewer setting ‘{key}’ ({accepted})"));
        match key {
            "editor" => match value {
                Value::Null => self.editor = None,
                Value::String(name) => self.editor = Some(name.clone()),
                _ => return invalid("an editor’s name"),
            },
            EDITOR_COMMAND => match value {
                Value::Null => self.editor_command = None,
                Value::String(text) if text.trim().is_empty() => self.editor_command = None,
                Value::String(text) => {
                    self.editor_command = Some(EditorCommand::parse(text).map_err(|error| error.to_string())?);
                }
                _ => return invalid("a command"),
            },
            "theme" => match value.as_str().and_then(|name| Theme::NAMES.iter().find(|(known, _)| *known == name)) {
                Some((_, theme)) => self.theme = *theme,
                None => return invalid("‘system’, ‘light’ or ‘dark’"),
            },
            "scroll_to_changes" | "open_problems_on_errors" | "wrap_lines" => {
                let Some(on) = value.as_bool() else {
                    return invalid("true or false");
                };
                match key {
                    "scroll_to_changes" => self.scroll_to_changes = on,
                    "open_problems_on_errors" => self.open_problems_on_errors = on,
                    _ => self.wrap_lines = on,
                }
            }
            "panel_side" => match value.as_str().and_then(|name| PanelSide::NAMES.iter().find(|(known, _)| *known == name)) {
                Some((_, side)) => self.panel_side = *side,
                None => return invalid("‘right’ or ‘bottom’"),
            },
            "panel_width" | "panel_height" => {
                let size = match value {
                    Value::Null => None,
                    _ => match value.as_u64().and_then(|size| u32::try_from(size).ok()) {
                        Some(size) => Some(size),
                        None => return invalid("a whole number of pixels"),
                    },
                };
                if key == "panel_width" {
                    self.panel_width = size;
                } else {
                    self.panel_height = size;
                }
            }
            "html_zoom" => match zoom_percent(value) {
                Some(zoom) => self.html_zoom = zoom,
                None => return invalid(&format!("a whole number from {} to {}", ZOOM_PERCENTS.start(), ZOOM_PERCENTS.end())),
            },
            "pdf_zoom" => match (value, zoom_percent(value)) {
                (Value::Null, _) => self.pdf_zoom = None,
                (_, Some(zoom)) => self.pdf_zoom = Some(zoom),
                (_, None) => {
                    return invalid(&format!("a whole number from {} to {}, or null", ZOOM_PERCENTS.start(), ZOOM_PERCENTS.end()));
                }
            },
            "controls_size" => match value.as_str().and_then(|name| ControlsSize::NAMES.iter().find(|(known, _)| *known == name)) {
                Some((_, size)) => self.controls_size = *size,
                None => return invalid("‘small’, ‘normal’ or ‘large’"),
            },
            _ => {}
        }
        Ok(())
    }

    /// The settings as the preview's pages read them, every key but the editor command
    /// (`editor` is left to the caller, which knows the editor in effect):
    /// `{"theme", "scroll_to_changes", "open_problems_on_errors", "wrap_lines",
    /// "panel_side", "panel_width", "panel_height", "html_zoom", "pdf_zoom",
    /// "controls_size"}`, a size `null` when it is the page's own, and `pdf_zoom` `null` for
    /// the level that fits the width of the PDF's first page in a narrower view, else 100%.
    pub fn to_json(&self) -> Map<String, Value> {
        let mut fields = Map::new();
        fields.insert(String::from("theme"), json!(self.theme.name()));
        fields.insert(String::from("scroll_to_changes"), json!(self.scroll_to_changes));
        fields.insert(String::from("open_problems_on_errors"), json!(self.open_problems_on_errors));
        fields.insert(String::from("wrap_lines"), json!(self.wrap_lines));
        fields.insert(String::from("panel_side"), json!(self.panel_side.name()));
        fields.insert(String::from("panel_width"), json!(self.panel_width));
        fields.insert(String::from("panel_height"), json!(self.panel_height));
        fields.insert(String::from("html_zoom"), json!(self.html_zoom));
        fields.insert(String::from("pdf_zoom"), json!(self.pdf_zoom));
        fields.insert(String::from("controls_size"), json!(self.controls_size.name()));
        fields
    }
}

/// Why a change of the viewer settings was not made ([`ViewerFile::change`]).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ViewerError {
    /// The change is not one a page may make: it names the editor command, a key that is
    /// not a viewer setting, or a value of the wrong kind or out of its range. The text says
    /// which, in one line.
    Refused(String),
    /// The file cannot be read or written ([`AuthorSettingsError`]). A file in which a
    /// viewer setting has a value of the wrong kind or out of its range cannot be read, and
    /// nothing is written into a file until it can be read.
    File(AuthorSettingsError),
}

impl fmt::Display for ViewerError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ViewerError::Refused(reason) => f.write_str(reason),
            ViewerError::File(error) => error.fmt(f),
        }
    }
}

impl std::error::Error for ViewerError {}

/// The viewer settings and the file that holds them: see the [module documentation](self).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ViewerFile {
    /// The file; `None` for settings in memory alone.
    path: Option<PathBuf>,
    /// The settings in effect.
    settings: ViewerSettings,
    /// Why the file cannot be read, when it cannot.
    unreadable: Option<ViewerError>,
}

impl ViewerFile {
    /// Reads the viewer settings from the file at `path`, as the system writes paths
    /// ([`author_settings::path_in`] gives it from the home folder), or holds them in
    /// memory when `path` is `None`. A file that does not exist gives the defaults, and a
    /// change creates it. A file
    /// that cannot be read gives the defaults too, and [`ViewerFile::unreadable`] says why.
    pub fn read(path: Option<PathBuf>) -> ViewerFile {
        let Some(path) = path else {
            return ViewerFile::in_memory();
        };
        let (settings, unreadable) = match author_settings::read(&path).map_err(ViewerError::File).and_then(|object| settings_of(&path, &object)) {
            Ok(settings) => (settings, None),
            Err(error) => (ViewerSettings::default(), Some(error)),
        };
        ViewerFile { path: Some(path), settings, unreadable }
    }

    /// The default settings, in memory alone: a change changes them and writes nothing.
    pub fn in_memory() -> ViewerFile {
        ViewerFile { path: None, settings: ViewerSettings::default(), unreadable: None }
    }

    /// The file, as the system writes paths; `None` for settings in memory alone.
    pub fn path(&self) -> Option<&Path> {
        self.path.as_deref()
    }

    /// The settings in effect.
    pub fn settings(&self) -> &ViewerSettings {
        &self.settings
    }

    /// Why the file cannot be read ([`AuthorSettingsError::Unreadable`] in
    /// [`ViewerError::File`]); `None` when it can, or does not exist.
    pub fn unreadable(&self) -> Option<&ViewerError> {
        self.unreadable.as_ref()
    }

    /// Changes the viewer settings by `changes`, a JSON object of the keys to change and
    /// their new values (`null` for a key's default), and writes them into the file. The
    /// file is read again as it is at this moment, the keys of `changes` are set in it, and
    /// every other key is kept, known or not; the settings in effect become those of the
    /// file written. The folder of the file is made when it does not exist.
    ///
    /// The key `editor` must name one of `editors` (the editors a place can be opened in).
    /// When it names [`CUSTOM`] and the file has no editor command, [`PLACEHOLDER_COMMAND`]
    /// is written as the editor command.
    ///
    /// # Errors
    ///
    /// [`ViewerError::Refused`] for a change that names the editor command, a key that is
    /// not a viewer setting, an editor not among `editors` or a value of the wrong kind or out
    /// of its range;
    /// [`ViewerError::File`] with [`AuthorSettingsError::Unreadable`] when the file cannot be
    /// read (it is then left as it is), and with [`AuthorSettingsError::Unwritable`] when it
    /// cannot be written. Nothing is changed in any of these cases.
    pub fn change(&mut self, changes: &Map<String, Value>, editors: &[&str]) -> Result<(), ViewerError> {
        refusal(changes, editors).map_or(Ok(()), |reason| Err(ViewerError::Refused(reason)))?;
        let Some(path) = self.path.clone() else {
            let mut settings = self.settings.clone();
            for (key, value) in changes {
                settings.set(key, value).map_err(ViewerError::Refused)?;
            }
            if chooses_custom(changes) && settings.editor_command.is_none() {
                settings.set(EDITOR_COMMAND, &json!(PLACEHOLDER_COMMAND)).map_err(ViewerError::Refused)?;
            }
            self.settings = settings;
            return Ok(());
        };
        let mut object = match author_settings::read(&path).map_err(ViewerError::File) {
            Ok(object) => object,
            Err(error) => {
                self.unreadable = Some(error.clone());
                return Err(error);
            }
        };
        // The file as it is now must be readable before anything is written into it.
        if let Err(error) = settings_of(&path, &object) {
            self.unreadable = Some(error.clone());
            return Err(error);
        }
        for (key, value) in changes {
            object.insert(key.clone(), value.clone());
        }
        let mut settings = ViewerSettings::of_json(&object).map_err(ViewerError::Refused)?;
        if chooses_custom(changes) && settings.editor_command.is_none() {
            object.insert(String::from(EDITOR_COMMAND), json!(PLACEHOLDER_COMMAND));
            settings = ViewerSettings::of_json(&object).map_err(ViewerError::Refused)?;
        }
        author_settings::write(&path, &object).map_err(ViewerError::File)?;
        self.settings = settings;
        self.unreadable = None;
        Ok(())
    }
}

/// The viewer settings of a process, shared by the preview servers it runs: see the [module
/// documentation](self), "The viewer settings of a process".
///
/// A clone is the same value: the program creates it once ([`SharedViewer::new`]) and gives
/// it to each [`Server::start`](super::server::Server::start).
#[derive(Clone)]
pub struct SharedViewer {
    held: Arc<Mutex<Held>>,
}

/// What a [`SharedViewer`] holds behind its lock.
struct Held {
    /// The viewer settings and their file.
    file: ViewerFile,
    /// The subscribers, each with the number that unsubscribes it.
    subscribers: Vec<(u64, Subscriber)>,
    /// The number of the next subscriber.
    next: u64,
}

/// A function told the viewer settings after each change ([`SharedViewer::subscribe`]).
type Subscriber = Box<dyn Fn(&ViewerFile) + Send>;

impl fmt::Debug for SharedViewer {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("SharedViewer").finish_non_exhaustive()
    }
}

impl SharedViewer {
    /// Creates the viewer settings of a process from `file` ([`ViewerFile::read`], or
    /// [`ViewerFile::in_memory`] without a file), with no subscriber.
    pub fn new(file: ViewerFile) -> SharedViewer {
        SharedViewer { held: Arc::new(Mutex::new(Held { file, subscribers: Vec::new(), next: 0 })) }
    }

    /// The viewer settings, locked until the value returned is dropped: while it is held, no
    /// other change is made and no subscriber is told anything.
    pub(crate) fn lock(&self) -> ViewerLock<'_> {
        ViewerLock { held: self.held.lock().unwrap_or_else(|poisoned| poisoned.into_inner()) }
    }

    /// Subscribes `subscriber`, which [`ViewerLock::tell`] calls with the viewer settings,
    /// while they are locked, until the value returned is dropped.
    pub(crate) fn subscribe(&self, subscriber: impl Fn(&ViewerFile) + Send + 'static) -> Subscription {
        let mut lock = self.lock();
        let number = lock.held.next;
        lock.held.next += 1;
        lock.held.subscribers.push((number, Box::new(subscriber)));
        Subscription { viewer: self.clone(), number }
    }
}

/// The viewer settings of a [`SharedViewer`], locked ([`SharedViewer::lock`]).
pub(crate) struct ViewerLock<'v> {
    held: MutexGuard<'v, Held>,
}

impl ViewerLock<'_> {
    /// The viewer settings and their file.
    pub(crate) fn file(&self) -> &ViewerFile {
        &self.held.file
    }

    /// Changes the viewer settings by `changes`, and writes them once into the file
    /// ([`ViewerFile::change`], whose errors this returns). The subscribers are told nothing
    /// ([`ViewerLock::tell`] tells them).
    pub(crate) fn change(&mut self, changes: &Map<String, Value>, editors: &[&str]) -> Result<(), ViewerError> {
        self.held.file.change(changes, editors)
    }

    /// Calls every subscriber with the viewer settings, in the order they subscribed.
    pub(crate) fn tell(&self) {
        for (_, subscriber) in &self.held.subscribers {
            subscriber(&self.held.file);
        }
    }
}

/// A subscriber of a [`SharedViewer`] ([`SharedViewer::subscribe`]): dropping it unsubscribes
/// it.
pub(crate) struct Subscription {
    viewer: SharedViewer,
    number: u64,
}

impl Drop for Subscription {
    fn drop(&mut self) {
        let removed = {
            let mut lock = self.viewer.lock();
            let at = lock.held.subscribers.iter().position(|(number, _)| *number == self.number);
            at.map(|at| lock.held.subscribers.remove(at))
        };
        // The subscriber is dropped once the lock is let go: what it holds may take the lock.
        drop(removed);
    }
}

/// The reason a page may not make the change `changes`, or `None` when it may: every key
/// must be a viewer setting other than the editor command, with a value of the right kind,
/// and an editor must be one of `editors`.
fn refusal(changes: &Map<String, Value>, editors: &[&str]) -> Option<String> {
    let mut check = ViewerSettings::default();
    for (key, value) in changes {
        if key == EDITOR_COMMAND {
            return Some(format!("Viewer setting ‘{EDITOR_COMMAND}’ may be written only in the file"));
        }
        if !KEYS.contains(&key.as_str()) {
            return Some(format!("Unknown viewer setting ‘{key}’ (viewer settings: ‘{}’)", page_keys().join("’, ‘")));
        }
        if key == "editor"
            && let Some(name) = value.as_str()
            && !editors.contains(&name)
        {
            let listed = if editors.is_empty() { String::from("none") } else { format!("‘{}’", editors.join("’, ‘")) };
            return Some(format!("Unknown editor ‘{name}’ (editors: {listed})"));
        }
        if let Err(reason) = check.set(key, value) {
            return Some(reason);
        }
    }
    None
}

/// The level of the zoom that `value` gives: a whole number within [`ZOOM_PERCENTS`]; `None`
/// for any other value.
fn zoom_percent(value: &Value) -> Option<u32> {
    value.as_u64().and_then(|zoom| u32::try_from(zoom).ok()).filter(|zoom| ZOOM_PERCENTS.contains(zoom))
}

/// Whether `changes` choose the editor command: their `editor` is [`CUSTOM`].
fn chooses_custom(changes: &Map<String, Value>) -> bool {
    changes.get("editor").and_then(Value::as_str) == Some(CUSTOM)
}

/// The keys a page may change: every key but the editor command.
fn page_keys() -> Vec<&'static str> {
    KEYS.iter().copied().filter(|key| *key != EDITOR_COMMAND).collect()
}

/// The settings that the object `object` of the file at `path` writes.
fn settings_of(path: &Path, object: &Map<String, Value>) -> Result<ViewerSettings, ViewerError> {
    ViewerSettings::of_json(object)
        .map_err(|reason| ViewerError::File(AuthorSettingsError::Unreadable { path: path.to_owned(), reason }))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A folder of its own for the test `name`, empty, under the system's temporary folder.
    fn folder(name: &str) -> PathBuf {
        let folder = std::env::temp_dir().join(format!("flm-viewer-{}", std::process::id())).join(name);
        let _ = std::fs::remove_dir_all(&folder);
        std::fs::create_dir_all(&folder).unwrap();
        folder
    }

    fn object(value: Value) -> Map<String, Value> {
        match value {
            Value::Object(object) => object,
            _ => panic!("an object"),
        }
    }

    const EDITORS: [&str; 2] = ["code", "custom"];

    #[test]
    fn a_write_keeps_the_keys_it_does_not_know_and_those_it_does_not_name() {
        let home = folder("unknown_keys");
        let path = author_settings::path_in(&home);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        let text = r#"{"future": {"a": [1, 2]}, "wrap_lines": false, "editor_command": "ed +{line} {file}"}"#;
        std::fs::write(&path, text).unwrap();
        let mut file = ViewerFile::read(Some(path.clone()));
        assert!(!file.settings().wrap_lines);
        file.change(&object(json!({ "scroll_to_changes": false, "editor": "custom" })), &EDITORS).unwrap();
        let written: Value = serde_json::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap();
        assert_eq!(
            written,
            json!({
                "future": {"a": [1, 2]},
                "wrap_lines": false,
                "editor_command": "ed +{line} {file}",
                "scroll_to_changes": false,
                "editor": "custom",
            })
        );
        assert_eq!(file.settings().editor.as_deref(), Some("custom"));
        assert!(!file.settings().scroll_to_changes);
    }

    #[test]
    fn choosing_the_editor_command_when_there_is_none_writes_the_placeholder() {
        let home = folder("placeholder");
        let path = author_settings::path_in(&home);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        // No editor command, then an empty one. (An editor command already there is kept:
        // `a_write_keeps_the_keys_it_does_not_know_and_those_it_does_not_name`.)
        for text in ["{}", r#"{"editor_command": ""}"#] {
            std::fs::write(&path, text).unwrap();
            let mut file = ViewerFile::read(Some(path.clone()));
            file.change(&object(json!({ "editor": "custom" })), &EDITORS).unwrap();
            let written: Value = serde_json::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap();
            assert_eq!(written, json!({ "editor": "custom", "editor_command": PLACEHOLDER_COMMAND }), "{text}");
            assert_eq!(file.settings().editor_command.as_ref().map(EditorCommand::text), Some(PLACEHOLDER_COMMAND));
        }
    }

    #[test]
    fn a_file_that_cannot_be_read_is_never_overwritten() {
        let home = folder("unreadable");
        let path = author_settings::path_in(&home);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        for text in ["{\"theme\": \"dark\",", "[1, 2]", "{\"theme\": \"blue\"}", "{\"editor_command\": \"ed '{file}\"}"] {
            std::fs::write(&path, text).unwrap();
            let mut file = ViewerFile::read(Some(path.clone()));
            assert_eq!(file.settings(), &ViewerSettings::default(), "{text}");
            assert!(matches!(file.unreadable(), Some(ViewerError::File(AuthorSettingsError::Unreadable { .. }))), "{text}");
            let refused = file.change(&object(json!({ "wrap_lines": false })), &EDITORS);
            assert!(matches!(refused, Err(ViewerError::File(AuthorSettingsError::Unreadable { .. }))), "{text}");
            assert_eq!(std::fs::read_to_string(&path).unwrap(), text);
            assert!(file.settings().wrap_lines, "{text}");
        }
        // Once the file can be read again, a change is written.
        std::fs::write(&path, "{\"theme\": \"light\"}").unwrap();
        let mut file = ViewerFile::read(Some(path.clone()));
        std::fs::write(&path, "{\"theme\": ").unwrap();
        assert!(file.change(&object(json!({ "wrap_lines": false })), &EDITORS).is_err());
        assert!(file.unreadable().is_some());
        std::fs::write(&path, "{\"theme\": \"light\"}").unwrap();
        file.change(&object(json!({ "wrap_lines": false })), &EDITORS).unwrap();
        assert_eq!(file.unreadable(), None);
        assert_eq!(file.settings().theme, Theme::Light);
        assert!(!file.settings().wrap_lines);
    }

    #[test]
    fn a_change_never_sets_the_editor_command_an_unknown_key_or_a_wrong_value() {
        let home = folder("refused");
        let path = author_settings::path_in(&home);
        let mut file = ViewerFile::read(Some(path.clone()));
        for change in [
            json!({ "editor_command": "sh -c {file}" }),
            json!({ "future": 1 }),
            json!({ "theme": "blue" }),
            json!({ "wrap_lines": "yes" }),
            json!({ "panel_width": -3 }),
            json!({ "editor": "nano" }),
            json!({ "theme": "dark", "editor_command": null }),
        ] {
            let refused = file.change(&object(change.clone()), &EDITORS);
            assert!(matches!(refused, Err(ViewerError::Refused(_))), "{change}");
        }
        assert!(!path.exists(), "nothing was written");
        assert_eq!(file.settings(), &ViewerSettings::default());
    }

    #[test]
    fn the_zoom_levels_are_whole_percents_from_25_to_500_and_the_size_of_the_controls_one_of_three() {
        let defaults = ViewerSettings::default();
        assert_eq!((defaults.html_zoom, defaults.pdf_zoom, defaults.controls_size), (100, None, ControlsSize::Normal));
        let fields = defaults.to_json();
        assert_eq!((&fields["html_zoom"], &fields["pdf_zoom"], &fields["controls_size"]), (&json!(100), &json!(null), &json!("normal")));
        // The ends of the range, and `null` for the PDF's level that fits the view.
        for (written, html, pdf, size) in [
            (json!({ "html_zoom": 25, "pdf_zoom": 500, "controls_size": "small" }), 25, Some(500), ControlsSize::Small),
            (json!({ "html_zoom": 500, "pdf_zoom": 25, "controls_size": "large" }), 500, Some(25), ControlsSize::Large),
            (json!({ "html_zoom": 133, "pdf_zoom": null, "controls_size": "normal" }), 133, None, ControlsSize::Normal),
        ] {
            let settings = ViewerSettings::of_json(&object(written.clone())).unwrap();
            assert_eq!((settings.html_zoom, settings.pdf_zoom, settings.controls_size), (html, pdf, size), "{written}");
            let fields = settings.to_json();
            for (key, value) in object(written.clone()) {
                assert_eq!(fields[&key], value, "{written}");
            }
        }
        // Out of the range, not a whole number, or of another kind: the file cannot be read,
        // and a change is refused.
        for wrong in [
            json!({ "html_zoom": 24 }),
            json!({ "html_zoom": 501 }),
            json!({ "html_zoom": 150.5 }),
            json!({ "html_zoom": -100 }),
            json!({ "html_zoom": null }),
            json!({ "html_zoom": "150" }),
            json!({ "pdf_zoom": 0 }),
            json!({ "pdf_zoom": 4_294_967_396_u64 }),
            json!({ "pdf_zoom": 1.5 }),
            json!({ "pdf_zoom": "fit" }),
            json!({ "controls_size": "huge" }),
            json!({ "controls_size": null }),
            json!({ "controls_size": 1.2 }),
        ] {
            assert!(ViewerSettings::of_json(&object(wrong.clone())).is_err(), "{wrong}");
            let mut file = ViewerFile::in_memory();
            assert!(matches!(file.change(&object(wrong.clone()), &EDITORS), Err(ViewerError::Refused(_))), "{wrong}");
            assert_eq!(file.settings(), &ViewerSettings::default(), "{wrong}");
        }
    }

    #[test]
    fn a_change_writes_the_zoom_levels_and_the_size_of_the_controls() {
        let home = folder("zoom");
        let path = author_settings::path_in(&home);
        let mut file = ViewerFile::read(Some(path.clone()));
        file.change(&object(json!({ "html_zoom": 150, "pdf_zoom": 67, "controls_size": "large" })), &EDITORS).unwrap();
        assert_eq!((file.settings().html_zoom, file.settings().pdf_zoom, file.settings().controls_size), (150, Some(67), ControlsSize::Large));
        // The reset of the PDF's level writes `null`, which the file keeps.
        file.change(&object(json!({ "pdf_zoom": null })), &EDITORS).unwrap();
        assert_eq!(file.settings().pdf_zoom, None);
        let written: Value = serde_json::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap();
        assert_eq!(written, json!({ "html_zoom": 150, "pdf_zoom": null, "controls_size": "large" }));
        assert_eq!(ViewerFile::read(Some(path.clone())).settings(), file.settings());
        // A level out of the range writes nothing.
        assert!(matches!(file.change(&object(json!({ "html_zoom": 600 })), &EDITORS), Err(ViewerError::Refused(_))));
        let unchanged: Value = serde_json::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap();
        assert_eq!(unchanged, written);
        assert_eq!(file.settings().html_zoom, 150);
    }
}
