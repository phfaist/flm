//! The place chooser of *Export as…*: the system's dialog for saving a file, attached to the
//! document's window.

use std::path::Path;

use flm_host::files::system::{from_system, to_system};
use flm_host::watch::export::ExportPlace;
use flm_host::watch::services::PlaceChooser;
use tauri::{AppHandle, Manager};
use tauri_plugin_dialog::DialogExt;

use crate::report;

/// The place chooser of the preview of one window: it shows the system's dialog for saving
/// a file, attached to the window, which it finds by its label.
pub struct DialogChooser {
    /// The app, which shows the dialog.
    pub app: AppHandle,
    /// The label of the document's window.
    pub label: String,
}

impl PlaceChooser for DialogChooser {
    /// Shows the dialog on the folder and the name suggested, with a filter of the name's
    /// extension, and waits for the author's answer: the server calls it on the thread of
    /// the request, never on the app's main thread. A place chosen that is not a file path,
    /// or that has no form as the host writes paths, is reported in a message dialog, and
    /// gives no place.
    fn choose(&self, suggested: &ExportPlace) -> Option<String> {
        let mut dialog = self.app.dialog().file().set_file_name(&suggested.name);
        if let Some(window) = self.app.get_webview_window(&self.label) {
            dialog = dialog.set_parent(&window);
        }
        if let Ok(folder) = to_system(&suggested.folder) {
            dialog = dialog.set_directory(folder);
        }
        if let Some(extension) = Path::new(&suggested.name).extension().and_then(|extension| extension.to_str()) {
            dialog = dialog.add_filter(format!("{} files", extension.to_uppercase()), &[extension]);
        }
        let chosen = match dialog.blocking_save_file()?.into_path() {
            Ok(chosen) => chosen,
            Err(error) => {
                report(&self.app, format!("Failed to read the place chosen for the export: {error}"));
                return None;
            }
        };
        match from_system(&chosen) {
            Ok(path) => Some(path),
            Err(error) => {
                report(&self.app, format!("Invalid place for the export: {error}"));
                None
            }
        }
    }
}
