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
use pdfcraft_engine::company_stamps::{self as stamps, CustomStamp, SavedSet, StampError, StampProblem, StampWords};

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
    /// The set as it was written, its file's bytes already dropped.
    Saved(Result<SavedSet, String>),
    Loaded(Result<Vec<CustomStamp>, String>),
}

/// Who the stamps are signed by, or that no name is set, with the way to where it is.
pub(crate) fn author_line(app: &mut PdfCraftApp, ui: &mut egui::Ui) {
    let author = app.comment_prefs.signer().to_owned();
    let unprintable = stamps::unprintable(&author);
    let button = if author.is_empty() {
        Notice::new(Tone::Warn, tl!("No name is set, so stamps show only the date and time.")).show(ui);
        tl!("Set your name…")
    } else {
        // A name can be as long as someone likes; the palette says enough of it to know it by.
        let shown: String = if author.chars().count() > 60 { author.chars().take(59).chain(['…']).collect() } else { author };
        Text::new(crate::i18n::fmt(tl!("Stamps are signed as {name}."), &[("name", &shown)])).show(ui);
        tl!("Change name…")
    };
    if !unprintable.is_empty() {
        let warning = crate::i18n::fmt(tl!("Stamps can't print {letters} from your name. Each shows as ?."), &[("letters", &unprintable)]);
        Notice::new(Tone::Warn, warning).show(ui);
    }
    if Button::new(button).tooltip(tl!("Opens Preferences")).show(ui).clicked() {
        app.open_preferences_at_name();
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
pub(crate) fn why(e: &StampError) -> String {
    let mb = stamps::megabytes;
    match e {
        StampError::TooLarge => {
            crate::i18n::fmt(tl!("That file is too large to be a stamp set (at most {n} MB)."), &[("n", &mb(stamps::MAX_SET_BYTES))])
        }
        StampError::NotASet => tl!("That file is not a stamp set.").to_owned(),
        StampError::Damaged => tl!("That stamp set is damaged.").to_owned(),
        StampError::Newer => tl!("That stamp set was made by a newer version of Trilogy PDF.").to_owned(),
        StampError::Empty => tl!("There are no stamps in the set.").to_owned(),
        StampError::TooMany => crate::i18n::fmt(tl!("That would be more than {n} stamps."), &[("n", &stamps::MAX_STAMPS.to_string())]),
        StampError::TooHeavy(bytes) => crate::i18n::fmt(
            tl!("Your stamps would take up {size} MB, and there is room for {n} MB. Delete some, or use smaller pictures."),
            &[("size", &mb(*bytes)), ("n", &mb(stamps::MAX_STORED_BYTES))],
        ),
        StampError::Stamp { name, reason } => {
            let reason = match reason {
                StampProblem::Name => tl!("its name or category is missing or too long").to_owned(),
                StampProblem::Words => {
                    crate::i18n::fmt(tl!("it needs between 1 and {n} characters of words"), &[("n", &stamps::MAX_WORDS.to_string())])
                }
                StampProblem::Colour => tl!("its colour isn't one").to_owned(),
                StampProblem::Line => tl!("its line is too long").to_owned(),
                StampProblem::Large => crate::i18n::fmt(tl!("its picture is larger than {n} MB"), &[("n", &mb(stamps::MAX_PICTURE_BYTES))]),
                StampProblem::Pixels(w, h) => too_many_pixels(*w, *h),
                StampProblem::Picture(e) => crate::i18n::fmt(tl!("its picture can't be read: {e}"), &[("e", e)]),
            };
            crate::i18n::fmt(tl!("The stamp \"{name}\" can't be used: {reason}."), &[("name", name), ("reason", &reason)])
        }
    }
}

/// Why a picture of `w` by `h` pixels is too large, to follow a colon.
pub(crate) fn too_many_pixels(w: u32, h: u32) -> String {
    let most = (stamps::MAX_PICTURE_PIXELS / 1_000_000).to_string();
    crate::i18n::fmt(
        tl!("its picture is {w} × {h} pixels, and a stamp takes at most {n} million"),
        &[("w", &w.to_string()), ("h", &h.to_string()), ("n", &most)],
    )
}

/// Write what of `set` can be shared with `write`.
fn write_to(set: &[CustomStamp], write: impl FnOnce(&[u8]) -> Result<(), String>) -> Result<SavedSet, String> {
    let mut saved = stamps::write_what_fits(set).map_err(|e| why(&e))?;
    write(&std::mem::take(&mut saved.file))?;
    Ok(saved)
}

/// What was saved, and by name what wasn't.
fn saved(set: &SavedSet) -> String {
    /// How many are named; the rest are counted.
    const NAMED: usize = 5;
    let lang = crate::i18n::current();
    let mut said = crate::i18n::trn(lang, set.saved as u64, "Saved {n} stamp", "Saved {n} stamps");
    if set.left_out.is_empty() {
        return said;
    }
    said.push_str(". ");
    said.push_str(tl!("Not in the file:"));
    for (i, (name, reason)) in set.left_out.iter().take(NAMED).enumerate() {
        let short: String = name.chars().take(40).collect();
        said.push_str(if i == 0 { " " } else { "; " });
        said.push_str(&match reason {
            StampError::TooMany | StampError::TooHeavy(_) => crate::i18n::fmt(tl!("\"{name}\" (the set is full)"), &[("name", &short)]),
            StampError::Stamp { reason: StampProblem::Large | StampProblem::Pixels(..), .. } => {
                crate::i18n::fmt(tl!("\"{name}\" (its picture is too large)"), &[("name", &short)])
            }
            _ => crate::i18n::fmt(tl!("\"{name}\" (it can't be used)"), &[("name", &short)]),
        });
    }
    let more = set.left_out.len().saturating_sub(NAMED);
    if more > 0 {
        said.push_str("; ");
        said.push_str(&crate::i18n::trn(lang, more as u64, "and {n} more", "and {n} more"));
    }
    said.push('.');
    said
}

impl PdfCraftApp {
    /// Keep `stamp` with the person's own and choose it, or say why there is no room for it.
    pub(crate) fn keep_stamp(&mut self, stamp: CustomStamp) {
        match stamps::keep_stamp(&mut self.custom_stamps, stamp) {
            Ok(at) => self.quick_tool = QuickTool::CustomStamp(at),
            Err(e) => self.notify_fmt("The stamp wasn't kept. {e}", &[("e", &why(&e))]),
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

    /// Save stamp set…: the person's own stamps, to a file they choose. One that a set can't take is left out and
    /// named, and stays with the person.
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
                let written =
                    write_to(&set, |bytes| app.host.files().write(&path, bytes, WriteIntent::SaveAs).map(|_| ()).map_err(|e| e.to_string()));
                app.stamp_set_done(SetDone::Saved(written));
            }
        });
    }

    /// Write `set` to `path` in the background.
    pub fn write_stamp_set(&mut self, path: PathBuf, set: Vec<CustomStamp>) {
        self.stamp_set_jobs.submit(SetJob::Save(path.clone()), Priority::VISIBLE, move |_| {
            SetDone::Saved(write_to(&set, |bytes| craft::atomic::atomic_write(&path, bytes).map_err(|e| e.to_string())))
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
            SetDone::Saved(Ok(set)) => self.notify(saved(&set)),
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

#[cfg(all(test, not(target_arch = "wasm32")))]
mod tests {
    use std::sync::Arc;

    use craft::settings::{Location, OpenOptions};

    use super::*;

    fn store(dir: &tempfile::TempDir) -> crate::settings::Store {
        crate::settings::Store::open_with(OpenOptions::new(Location::Dir(dir.path().into()))).0
    }

    /// The app started again over the settings in `dir`.
    fn started(dir: &tempfile::TempDir) -> PdfCraftApp {
        let mut app = PdfCraftApp::for_unit_tests();
        let store = store(dir);
        app.apply_settings(store.get());
        app.attach_settings(store);
        app
    }

    /// A stamp that shows a picture whose file is `len` bytes long.
    fn picture(name: &str, len: usize) -> CustomStamp {
        let mut data = pdfcraft_engine::export::encode_png(1, 1, &[90, 90, 200, 255]).unwrap_or_default();
        data.resize(len.max(data.len()), 0);
        let (category, file) = ("Site".to_owned(), "logo.png".to_owned());
        CustomStamp { category, name: name.into(), file, page: 0, data: Arc::new(data), line: Some("It's {name}'s \\".into()), words: None }
    }

    /// Pictures that take up the `room` in the settings, to within a kilobyte.
    fn pictures(room: usize) -> Vec<CustomStamp> {
        let mut library: Vec<CustomStamp> = Vec::new();
        while room - stamps::stored_size(&library) > 1000 {
            let left = room - stamps::stored_size(&library) - 400;
            library.push(picture(&format!("Plan {}", library.len()), stamps::MAX_PICTURE_BYTES.min(left / 4 * 3)));
        }
        library
    }

    fn said(app: &mut PdfCraftApp) -> String {
        format!("{:?}", std::mem::take(&mut app.posted_notices))
    }

    #[test]
    fn the_largest_set_is_kept_with_the_other_preferences_after_a_restart() {
        let dir = tempfile::tempdir().unwrap();
        let set = pictures(stamps::MAX_STORED_BYTES);
        let file = stamps::write_set(&set).unwrap();
        let mut app = started(&dir);
        app.stamp_set_done(SetDone::Loaded(stamps::read_set(&file).map_err(|e| why(&e))));
        assert!(app.custom_stamps == set);
        app.comment_prefs.author = "Zoë Müller".to_owned();
        app.save_settings();
        assert!(!said(&mut app).contains("can't be saved"));
        let kept = std::fs::metadata(dir.path().join("config.toml")).unwrap().len();
        assert!(kept < stamps::MAX_STORED_BYTES as u64 + (1 << 16), "the stamps take no more than was counted: {kept}");

        let mut app = started(&dir);
        assert!(app.custom_stamps == set);
        assert_eq!(app.comment_prefs.signer(), "Zoë Müller");

        // One picture more is refused with the sizes, whichever way it comes, and nothing changes.
        let more = picture("One more", 2000);
        app.stamp_set_done(SetDone::Loaded(Ok(vec![more.clone()])));
        let refused = said(&mut app);
        assert!(refused.contains("No stamps were loaded") && refused.contains(&stamps::megabytes(stamps::MAX_STORED_BYTES)), "{refused}");
        app.start_custom_stamp(&egui::Context::default(), "more.png".into(), more.data.to_vec());
        let refused = said(&mut app);
        assert!(refused.contains("more.png") && refused.contains("MB"), "{refused}");
        assert!(app.stamp_dialog.is_none(), "refused before anything is filled in");
        app.keep_stamp(more.clone());
        assert!(said(&mut app).contains("wasn't kept"));
        assert!(app.custom_stamps == set);

        // Deleting one makes the room.
        app.custom_stamps.pop();
        app.keep_stamp(more);
        assert_eq!(app.custom_stamps.len(), set.len());
        assert_eq!(said(&mut app), "[]");
    }

    #[test]
    fn stamps_already_past_the_limit_are_opened_used_and_deleted() {
        let dir = tempfile::tempdir().unwrap();
        let mut over = pictures(stamps::MAX_STORED_BYTES);
        over.push(picture("Past it", 100_000));
        let mut app = started(&dir);
        app.custom_stamps = over.clone();
        app.save_settings();
        let mut app = started(&dir);
        assert!(app.custom_stamps == over);
        app.stamp_set_done(SetDone::Loaded(Ok(vec![over[0].clone()])));
        assert!(said(&mut app).contains("already have"), "a set with nothing new needs no room");
        app.custom_stamps.remove(0);
        app.save_settings();
        assert!(started(&dir).custom_stamps == over[1..]);
    }

    #[test]
    fn preferences_that_cannot_be_written_are_said_once_until_they_can() {
        let dir = tempfile::tempdir().unwrap();
        let mut app = started(&dir);
        let ctx = egui::Context::default();
        let said = |app: &mut PdfCraftApp| crate::notices::texts(app, &ctx).iter().filter(|text| text.contains("can't be saved")).count();
        let fits = pictures(1 << 20);
        app.custom_stamps = pictures(usize::try_from(craft::settings::store::MAX_CONFIG_BYTES).unwrap() + (1 << 20));
        app.save_settings();
        assert_eq!(said(&mut app), 1);
        app.save_settings();
        assert_eq!(said(&mut app), 1, "not again every time the app tries");
        app.custom_stamps = fits.clone();
        app.save_settings();
        assert_eq!(said(&mut app), 0, "it goes once they are saved");
        assert!(started(&dir).custom_stamps == fits);
        app.custom_stamps = pictures(usize::try_from(craft::settings::store::MAX_CONFIG_BYTES).unwrap() + (1 << 20));
        app.save_settings();
        assert_eq!(said(&mut app), 1, "a new failure is said again");
        app.save_settings();
        app.custom_stamps.clear();
        app.save_settings();
        assert_eq!(said(&mut app), 0);
    }

    #[test]
    fn a_stamp_left_out_for_its_size_says_so() {
        let mut huge = picture("Huge scan", 100);
        let mut data = huge.data.to_vec();
        // The header claims 20000 by 20000 pixels.
        data[16..24].copy_from_slice(&[0, 0, 0x4e, 0x20, 0, 0, 0x4e, 0x20]);
        huge.data = Arc::new(data);
        let broken = CustomStamp { data: Arc::new(vec![7; 9]), ..picture("Broken", 100) };
        let heavy = picture("Heavy file", stamps::MAX_PICTURE_BYTES + 1);
        let set = write_to(&[picture("Logo", 100), huge, broken, heavy], |_| Ok(())).unwrap();
        let said = saved(&set);
        for part in ["\"Huge scan\" (its picture is too large)", "\"Heavy file\" (its picture is too large)", "\"Broken\" (it can't be used)"] {
            assert!(said.contains(part), "{said}");
        }
    }
}
