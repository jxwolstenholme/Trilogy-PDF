//! Company stamps in the stamps palette: who a stamp is signed by, stamps made of words, and
//! stamp sets saved to a file and loaded from a colleague's.

use std::path::PathBuf;

use craft::host::queue::Priority;
use craft::host::{PickRequest, Picked, WriteIntent};
use craft::theme::variant::Tone;
use craft::ui::buttons::Button;
use craft::ui::contract::{Bind, Props as _, Show as _, ShowContainer as _};
use craft::ui::display::Text;
use craft::ui::layout_components::Row;
use craft::ui::notices::Notice;
use craft::ui::patterns::form_dialogs::{DialogFields, HostedParamDialog, Param, ParamDialog, ParamKind};
use craft::ui::sections::Section;
use craft::ui::text::TextField;
use pdfcraft_engine::StampKind;
use pdfcraft_engine::company_stamps::{self as stamps, CustomStamp, StampError, StampProblem, StampWords};

use super::stamps_ui::{CATEGORY, categories, category_param, last_category};
use crate::{PdfCraftApp, QuickTool};

/// The key of the Create Stamp from Words dialog, and its fields.
pub(crate) const WORDS_DIALOG: &str = "comment.stamp.words";
const WORDS: &str = "words";
const COLOUR: &str = "colour";
const SHOW_NAME: &str = "show_name";
const SHOW_DATE: &str = "show_date";
const SHOW_TIME: &str = "show_time";

/// The colours a stamp of words comes in, by the name people know them: each means what it does on the company's
/// stamp of that colour. Black is the rest.
const COLOURS: [(&str, &str, Option<StampKind>); 8] = [
    ("green", "Green", Some(StampKind::TrilogyApproved)),
    ("amber", "Amber", Some(StampKind::TrilogyComments)),
    ("red", "Red", Some(StampKind::TrilogyRevise)),
    ("blue", "Blue", Some(StampKind::TrilogyInformation)),
    ("grey", "Grey", Some(StampKind::TrilogySuperseded)),
    ("purple", "Purple", Some(StampKind::TrilogyDraft)),
    ("teal", "Teal", Some(StampKind::TrilogyReceived)),
    ("black", "Black", None),
];

/// A stamp set read or written off the UI thread.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub(crate) enum SetJob {
    Save(PathBuf),
    Load(PathBuf),
}

/// What became of one.
pub(crate) enum SetDone {
    Saved(Result<usize, String>),
    Loaded(Result<Vec<CustomStamp>, String>),
}

/// Who the stamps are signed by, or that no name is set, with the way to where it is.
pub(crate) fn author_line(app: &mut PdfCraftApp, ui: &mut egui::Ui) {
    let author = app.comment_prefs.author.trim().to_owned();
    let button = if author.is_empty() {
        Notice::new(Tone::Warn, tl!("No name is set, so stamps show only the date and time.")).show(ui);
        tl!("Set your name…")
    } else {
        // A name can be as long as someone likes; the palette says enough of it to know it by.
        let shown: String = if author.chars().count() > 60 { author.chars().take(59).chain(['…']).collect() } else { author };
        Text::new(crate::i18n::fmt(tl!("Stamps are signed as {name}."), &[("name", &shown)])).show(ui);
        tl!("Change name…")
    };
    if Button::new(button).tooltip(tl!("Opens Preferences")).show(ui).clicked() {
        app.open_preferences_at("comment");
    }
}

/// The buttons that make a stamp of words, and share the person's stamps.
pub(crate) fn sharing(app: &PdfCraftApp, ui: &mut egui::Ui) {
    Section::fixed(tl!("Share your stamps")).id_salt("stamp-sets").show(ui, |ui, _| {
        Notice::new(Tone::Neutral, tl!("Save your own stamps to a file and send it to your team. Loading a set adds its stamps to yours.")).show(ui);
        Row::new().wrap(true).show(ui, |ui, _| {
            Button::command("comment.stamp.save_set").enabled(!app.custom_stamps.is_empty()).show(ui);
            Button::command("comment.stamp.load_set").show(ui);
        });
    });
}

/// Why a stamp or a set can't be used, for the person.
fn why(e: &StampError) -> String {
    let mb = |bytes: usize| (bytes >> 20).to_string();
    match e {
        StampError::TooLarge => {
            crate::i18n::fmt(tl!("That file is too large to be a stamp set (at most {n} MB)."), &[("n", &mb(stamps::MAX_SET_BYTES))])
        }
        StampError::NotASet => tl!("That file is not a stamp set.").to_owned(),
        StampError::Damaged => tl!("That stamp set is damaged.").to_owned(),
        StampError::Newer => tl!("That stamp set was made by a newer version of Trilogy PDF.").to_owned(),
        StampError::Empty => tl!("There are no stamps in the set.").to_owned(),
        StampError::TooMany => crate::i18n::fmt(tl!("That would be more than {n} stamps."), &[("n", &stamps::MAX_STAMPS.to_string())]),
        StampError::TooHeavy => {
            crate::i18n::fmt(tl!("The stamps' pictures would be more than {n} MB together."), &[("n", &mb(stamps::MAX_LIBRARY_BYTES))])
        }
        StampError::Stamp { name, reason } => {
            let reason = match reason {
                StampProblem::Name => tl!("its name or category is missing or too long").to_owned(),
                StampProblem::Words => {
                    crate::i18n::fmt(tl!("it needs between 1 and {n} characters of words"), &[("n", &stamps::MAX_WORDS.to_string())])
                }
                StampProblem::Colour => tl!("its colour isn't one").to_owned(),
                StampProblem::Line => tl!("its line is too long").to_owned(),
                StampProblem::Large => crate::i18n::fmt(tl!("its picture is larger than {n} MB"), &[("n", &mb(stamps::MAX_PICTURE_BYTES))]),
                StampProblem::Picture(e) => crate::i18n::fmt(tl!("its picture can't be read: {e}"), &[("e", e)]),
            };
            crate::i18n::fmt(tl!("The stamp \"{name}\" can't be used: {reason}."), &[("name", name), ("reason", &reason)])
        }
    }
}

impl PdfCraftApp {
    /// Keep `stamp` with the person's own and choose it, or say why it can't be kept.
    pub(crate) fn keep_stamp(&mut self, stamp: CustomStamp) {
        match stamps::keep_stamp(&mut self.custom_stamps, stamp) {
            Ok(i) => self.quick_tool = QuickTool::CustomStamp(i),
            Err(e) => self.notify(why(&e)),
        }
    }

    /// Open the Create Stamp from Words dialog.
    pub(crate) fn create_words_stamp(&mut self, ctx: &egui::Context) {
        let existing = categories(&self.custom_stamps);
        let mut fields = DialogFields::from_pairs([(CATEGORY, last_category(&self.custom_stamps)), (WORDS, String::new())]);
        for part in [SHOW_NAME, SHOW_DATE, SHOW_TIME] {
            fields.set(part, true);
        }
        let dialog = HostedParamDialog::new(ctx, WORDS_DIALOG, fields, move |fields| {
            let filled = |key: &str| fields.text(key).is_some_and(|t| !t.trim().is_empty());
            let ready = filled(WORDS) && filled(CATEGORY);
            let colours = COLOURS.iter().map(|(id, label, _)| ((*id).to_owned(), tl!(label).into())).collect();
            let params = vec![
                Param::custom(WORDS, tl!("Words"), |ui, fields, _| {
                    let mut value = fields.text(WORDS).unwrap_or_default().to_owned();
                    let shown = TextField::new(tl!("Words"), Bind::bound(&mut value)).limit(stamps::MAX_WORDS).show(ui);
                    fields.set(WORDS, value);
                    shown.response
                }),
                Param::new(COLOUR, tl!("Colour"), ParamKind::choice(colours, COLOURS.first().map(|(id, ..)| (*id).to_owned()))),
                category_param(&existing),
                Param::new(SHOW_NAME, tl!("Add your name"), ParamKind::bool(true)),
                Param::new(SHOW_DATE, tl!("Add the date"), ParamKind::bool(true)),
                Param::new(SHOW_TIME, tl!("Add the time"), ParamKind::bool(true)),
            ];
            ParamDialog::new(WORDS_DIALOG, tl!("Create Stamp from Words"), params)
                .ok_enabled(ready)
                .ok_reason(tl!("Give the stamp its words and a category").into())
                .values(Bind::bound(fields))
        });
        crate::dialogs::host::open(self, dialog);
    }

    /// Makes the stamp the dialog's answer asks for.
    pub(crate) fn finish_words_stamp(&mut self, fields: &DialogFields) {
        let part = |key: &str| fields.bool(key).unwrap_or(true);
        let chosen = fields.text(COLOUR).and_then(|c| COLOURS.iter().find(|(id, ..)| *id == c)).or(COLOURS.first());
        let words = StampWords {
            words: fields.text(WORDS).unwrap_or_default().to_owned(),
            color: chosen.and_then(|(_, _, like)| *like).map_or([0.0; 3], StampKind::color),
            name: part(SHOW_NAME),
            date: part(SHOW_DATE),
            time: part(SHOW_TIME),
        };
        match CustomStamp::from_words(fields.text(CATEGORY).unwrap_or_default(), words) {
            Ok(stamp) => self.keep_stamp(stamp),
            Err(e) => self.notify(why(&e)),
        }
    }

    /// Save stamp set…: every stamp of the person's own, to a file they choose.
    pub(crate) fn save_stamp_set(&mut self) {
        if self.custom_stamps.is_empty() {
            self.notify_tr("You have no stamps of your own to save yet");
            return;
        }
        let set = self.custom_stamps.clone();
        let request = PickRequest::save("stamp-set").title(tl!("Save stamp set")).file_name("stamp-set.json").filter("JSON", &["json"]);
        self.pick_file(request, None, move |app: &mut PdfCraftApp, _: &egui::Context, picked: Picked| {
            let Some(path) = picked.first_path() else { return };
            if matches!(picked, Picked::Saved { .. }) {
                app.write_stamp_set(path, set);
            } else {
                // The web, which has no files of its own to write from a job.
                let written = stamps::write_set(&set)
                    .map_err(|e| why(&e))
                    .and_then(|bytes| app.host.files().write(&path, &bytes, WriteIntent::SaveAs).map_err(|e| e.to_string()));
                app.stamp_set_done(SetDone::Saved(written.map(|_| set.len())));
            }
        });
    }

    /// Write `set` to `path` in the background.
    pub fn write_stamp_set(&mut self, path: PathBuf, set: Vec<CustomStamp>) {
        self.stamp_set_jobs.submit(SetJob::Save(path.clone()), Priority::VISIBLE, move |_| {
            let written =
                stamps::write_set(&set).map_err(|e| why(&e)).and_then(|bytes| craft::atomic::atomic_write(&path, &bytes).map_err(|e| e.to_string()));
            SetDone::Saved(written.map(|()| set.len()))
        });
    }

    /// Load stamp set…: add a colleague's stamps to the person's own.
    pub(crate) fn load_stamp_set(&mut self) {
        let request = PickRequest::open("stamp-set").title(tl!("Load stamp set")).filter("JSON", &["json"]);
        self.pick_file(request, None, |app: &mut PdfCraftApp, _: &egui::Context, picked: Picked| match picked {
            Picked::Contents(files) => {
                if let Some((_, bytes)) = files.first() {
                    app.stamp_set_done(SetDone::Loaded(stamps::read_set(bytes).map_err(|e| why(&e))));
                }
            }
            picked => {
                if let Some(path) = picked.first_path() {
                    app.read_stamp_set(path);
                }
            }
        });
    }

    /// Read the set at `path` in the background, then add it.
    pub fn read_stamp_set(&mut self, path: PathBuf) {
        self.stamp_set_jobs.submit(SetJob::Load(path.clone()), Priority::VISIBLE, move |_| {
            SetDone::Loaded(stamps::read_set_file(&path).map_err(|e| e.to_string()).and_then(|set| set.map_err(|e| why(&e))))
        });
    }

    /// Takes the finished stamp set jobs, once a frame.
    pub(crate) fn drain_stamp_sets(&mut self) {
        while let Some(done) = self.stamp_set_jobs.try_recv() {
            self.stamp_set_done(done.result);
        }
    }

    fn stamp_set_done(&mut self, done: SetDone) {
        match done {
            SetDone::Saved(Ok(n)) => self.notify(crate::i18n::trn(crate::i18n::current(), n as u64, "Saved {n} stamp", "Saved {n} stamps")),
            SetDone::Saved(Err(e)) => self.notify_fmt("The stamp set wasn't saved. {e}", &[("e", &e)]),
            SetDone::Loaded(Err(e)) => self.notify_fmt("No stamps were loaded. {e}", &[("e", &e)]),
            SetDone::Loaded(Ok(set)) => match stamps::add_stamps(&mut self.custom_stamps, set) {
                Ok(0) => self.notify_tr("You already have every stamp in that set"),
                Ok(n) => self.notify(crate::i18n::trn(crate::i18n::current(), n as u64, "Added {n} stamp to yours", "Added {n} stamps to yours")),
                Err(e) => self.notify_fmt("No stamps were loaded. {e}", &[("e", &why(&e))]),
            },
        }
    }
}
