//! The import of workout files: reading a file, and the summary that says what became of each file. The workspace reads and saves the files, because it owns the workouts; this module holds the parts that the reading and the summary share.

use std::fs::File;
use std::io::Read;
use std::path::Path;

use adw::prelude::*;
use flywheel_core::{Format, ImportError, ImportNote, MAX_FILE_BYTES};

/// A workout that was imported: the name it was saved under, and the notes on what was changed or left out to read it.
pub(crate) struct Imported {
    pub name: String,
    pub notes: Vec<ImportNote>,
}

/// What became of one file that the rider chose to import.
pub(crate) struct FileResult {
    /// The name of the file, without its folder.
    pub file: String,
    /// The workout that was imported, or the reason the file was not.
    pub outcome: Result<Imported, String>,
}

/// Reads a workout file of `format` as text. A file over the size limit is refused once it is read past the limit, and a file that is not UTF-8 is refused as not XML for a ZWO file and as not plain text for the others.
pub(crate) fn read_workout_file(path: &Path, format: Format) -> Result<String, String> {
    let file = File::open(path).map_err(|_| "The file could not be opened.".to_owned())?;
    let mut bytes = Vec::new();
    file.take(MAX_FILE_BYTES as u64 + 1)
        .read_to_end(&mut bytes)
        .map_err(|_| "The file could not be read.".to_owned())?;
    if bytes.len() > MAX_FILE_BYTES {
        return Err(ImportError::TooLarge.to_string());
    }
    String::from_utf8(bytes).map_err(|_| {
        match format {
            Format::Zwo => ImportError::NotXml,
            Format::Mrc | Format::Erg => ImportError::NotText,
        }
        .to_string()
    })
}

/// The line the summary shows under a file's name: the name the workout was saved under, then its notes, or the reason the file was not imported.
pub(crate) fn outcome_text(outcome: &Result<Imported, String>) -> String {
    match outcome {
        Ok(imported) => std::iter::once(format!("Imported as \"{}\".", imported.name))
            .chain(imported.notes.iter().map(ToString::to_string))
            .collect::<Vec<_>>()
            .join(" "),
        Err(reason) => reason.clone(),
    }
}

/// The summary of an import: one row per file, with the file's name and what became of it. The rows show their text as it is, without markup.
pub(crate) fn summary_dialog(results: &[FileResult]) -> adw::AlertDialog {
    let list = gtk::ListBox::new();
    list.add_css_class("boxed-list");
    list.set_selection_mode(gtk::SelectionMode::None);
    for result in results {
        let row = adw::ActionRow::new();
        row.set_use_markup(false);
        row.set_title(&result.file);
        row.set_subtitle(&outcome_text(&result.outcome));
        list.append(&row);
    }

    let dialog = adw::AlertDialog::new(Some("Import finished"), None);
    dialog.add_response("close", "Close");
    dialog.set_close_response("close");
    dialog.set_default_response(Some("close"));
    dialog.set_extra_child(Some(&list));
    dialog
}
