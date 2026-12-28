//! Company stamps: signing them, placing them and sharing a set of them.

use std::sync::Arc;

use pdfcraft_cos::{Dict, Object, PdfString};
use pdfcraft_engine::company_stamps::{
    CustomStamp, MAX_PICTURE_BYTES, MAX_SET_BYTES, MAX_STAMPS, MAX_STORED_BYTES, StampError, StampWords, add_stamps, builtin_edit, keep_stamp,
    read_set, read_set_file, room_for, stored_size, unprintable, write_set, write_what_fits,
};
use pdfcraft_engine::{DocId, Edit, Session, StampGroup, StampKind};
use serde_json::{Value, json};

fn session() -> Session {
    Session::new().with_clock(|| 1_700_000_000)
}

fn blank(s: &mut Session, degrees: i64) -> DocId {
    let doc = pdfcraft_create::blank(400.0, 600.0, 1).unwrap();
    let bytes = pdfcraft_cos::write_full(&doc, &Default::default()).unwrap();
    let id = s.open("drawing.pdf", None, Arc::new(bytes), None).unwrap();
    if degrees != 0 {
        s.apply(id, Edit::RotatePages { pages: vec![0], degrees }).unwrap();
    }
    id
}

fn words(text: &str) -> CustomStamp {
    let words = StampWords { words: text.into(), color: [0.4, 0.1, 0.5], name: true, date: true, time: true };
    CustomStamp::from_words("Site", words).unwrap()
}

/// A picture `side` pixels square.
fn picture(name: &str, side: u32) -> CustomStamp {
    let png = pdfcraft_engine::export::encode_png(side, side, &[90, 90, 200, 255].repeat((side * side) as usize)).unwrap();
    CustomStamp {
        category: "Site".into(),
        name: name.into(),
        file: "logo.png".into(),
        page: 0,
        data: Arc::new(png),
        line: Some("Received {date}".into()),
        words: None,
    }
}

/// The dictionary of the stamp in `bytes`.
fn saved_stamp(bytes: Arc<Vec<u8>>) -> Dict {
    let pdf = pdfcraft_cos::Document::open(bytes).unwrap();
    pdf.scan_objects().find_map(|(_, o)| o.as_dict().filter(|d| d.name(b"Subtype") == Some(b"Stamp")).cloned()).expect("a stamp in the saved file")
}

fn text(d: &Dict, key: &[u8]) -> Option<String> {
    d.get(key).and_then(Object::as_string).map(PdfString::to_text)
}

/// A stamp as the page shows it, cut out of a rendering.
#[derive(Clone)]
struct Shown {
    /// Rows of whether each pixel is ink rather than paper or tint.
    ink: Vec<Vec<bool>>,
}

impl Shown {
    const SCALE: f32 = 4.0;

    /// The box `[left, top, width, height]` (points, as displayed) of the first page of `pdf`.
    fn new(pdf: Arc<Vec<u8>>, [left, top, width, height]: [f32; 4]) -> Self {
        let mut renderer = pdfcraft_render::PageRenderer::new(pdf, pdfcraft_render::RenderConfig::default());
        let out = renderer.render(pdfcraft_render::RenderRequest { page: 0, scale: Self::SCALE, ..Default::default() });
        let px = |v: f32| (v * Self::SCALE).round() as usize;
        let ink = |x: usize, y: usize| out.rgba[(y * out.width as usize + x) * 4..][..3].iter().any(|v| *v < 150);
        let ink = (px(top)..px(top) + px(height)).map(|y| (px(left)..px(left) + px(width)).map(|x| ink(x, y)).collect()).collect();
        Self { ink }
    }

    /// The share of pixels that are ink in one and not in the other.
    fn differs(&self, other: &Self) -> f64 {
        let (a, b): (Vec<_>, Vec<_>) = (self.ink.concat(), other.ink.concat());
        assert_eq!(a.len(), b.len(), "the same size");
        a.iter().zip(&b).filter(|(a, b)| a != b).count() as f64 / a.len() as f64
    }

    /// The clear space (points) between the frame and the ink, left and right, in the band `from..to` of the height.
    fn margins(&self, from: f64, to: f64) -> (f64, f64) {
        let at = |share: f64| (self.ink.len() as f64 * share) as usize;
        let band = &self.ink[at(from)..at(to)];
        let width = band[0].len();
        // Past the frame, which is under 4 pt wide.
        let frame = (4.5 * Self::SCALE) as usize;
        let clear = |x: &usize| band.iter().all(|row| !row[*x]);
        let (left, right) = ((frame..width).take_while(clear).count(), (0..width - frame).rev().take_while(clear).count());
        (left as f64 / f64::from(Self::SCALE), right as f64 / f64::from(Self::SCALE))
    }
}

#[test]
fn the_words_and_the_line_are_centred_in_the_frame() {
    let mut s = session();
    let id = blank(&mut s, 0);
    let info = s.get(id).unwrap().info.pages[0].clone();
    let by = |s: &Session, who: &str| s.stamp_signature(who, true, true, true);
    let mut edits: Vec<(String, Edit)> = Vec::new();
    for kind in StampKind::ALL.into_iter().filter(|k| k.group() == StampGroup::Trilogy) {
        for who in ["Zoë Müller", "Alexandra Montgomery-Featherstonehaugh", "Łukasz Żółć"] {
            edits.push((format!("{} / {who}", kind.label()), builtin_edit(&info, 0, [200.0, 300.0], kind, by(&s, who), who)));
        }
    }
    for own in ["OK", "illicit fill in the till", "WWWWWWWWWWWW", "Checked against the structural engineer's latest drawings"] {
        edits.push((own.to_owned(), words(own).edit(&info, 0, [200.0, 300.0], by(&s, "Ada"), "Ada")));
    }
    for (what, edit) in edits {
        s.apply(id, edit).unwrap();
        let r = s.get(id).unwrap().info.annotations[0].rect;
        let shown = Shown::new(s.save_bytes(id).unwrap(), [r[0], 600.0 - r[3], r[2] - r[0], r[3] - r[1]]);
        for (part, (left, right)) in [("words", shown.margins(0.22, 0.52)), ("line", shown.margins(0.6, 0.85))] {
            println!("{what}, {part}: left {left:.2} pt, right {right:.2} pt");
            assert!((left - right).abs() <= 1.5, "{what}: the {part} has {left} pt on its left and {right} pt on its right");
        }
        s.undo(id).unwrap();
    }
}

#[test]
fn a_signature_says_what_was_asked_and_nothing_empty() {
    let s = session();
    let line = |who: &str, n, d, t| s.stamp_signature(who, n, d, t);
    assert_eq!(line(" Zoë  Müller ", true, true, true).unwrap(), "By Zoë Müller at 10:13 pm, 14 Nov 2023");
    assert_eq!(line("Ada", true, true, false).unwrap(), "By Ada, 14 Nov 2023");
    assert_eq!(line("Ada", true, false, true).unwrap(), "By Ada at 10:13 pm");
    assert_eq!(line("Ada", true, false, false).unwrap(), "By Ada");
    assert_eq!(line("Ada", false, true, true).unwrap(), "10:13 pm, 14 Nov 2023");
    assert_eq!(line("", true, true, true).unwrap(), "10:13 pm, 14 Nov 2023", "no stray \"By\" without a name");
    assert_eq!(line("  \n", true, false, false), None);
    assert_eq!(line("Ada", false, false, false), None);
    assert_eq!(line("Ada\nLovelace\0", true, false, false).unwrap(), "By Ada Lovelace", "one line");
}

#[test]
fn a_day_of_one_digit_and_an_early_hour_are_written_without_a_zero() {
    // 2 October 2026, 09:05.
    let s = Session::new().with_clock(|| 1_790_931_900);
    assert_eq!(s.stamp_signature("Ada", true, true, true).unwrap(), "By Ada at 9:05 am, 2 Oct 2026");
}

#[test]
fn a_very_long_name_is_cut_and_the_date_and_time_are_kept() {
    let s = session();
    for name in ["W".repeat(100_000), "Wolfeschlegelsteinhausen ".repeat(20), "é".repeat(200)] {
        let line = s.stamp_signature(&name, true, true, true).unwrap();
        assert!(line.starts_with("By ") && line.ends_with("… at 10:13 pm, 14 Nov 2023"), "{line}");
        assert!(line.chars().count() <= pdfcraft_engine::MAX_STAMP_LINE);
    }
}

/// Each company stamp and a words stamp, on every page rotation: one undo step, upright as displayed, and with its own
/// drawing in the saved file.
#[test]
fn stamps_are_placed_upright_centred_and_in_one_step_on_turned_pages() {
    for own in [false, true] {
        let mut upright = None;
        for degrees in [0, 90, 180, 270] {
            let mut s = session();
            let id = blank(&mut s, degrees);
            let info = s.get(id).unwrap().info.pages[0].clone();
            let by = s.stamp_signature("Zoë", true, true, true);
            let edit = if own {
                words("Checked on site").edit(&info, 0, [200.0, 150.0], by, "Zoë")
            } else {
                builtin_edit(&info, 0, [200.0, 150.0], StampKind::TrilogyComments, by, "Zoë")
            };
            s.apply(id, edit).unwrap();
            assert_eq!(s.get(id).unwrap().can_undo(), Some("Add stamp"));
            let r = s.get(id).unwrap().info.annotations[0].rect;
            let (a, b) = (info.user_to_view(r[0], r[1]), info.user_to_view(r[2], r[3]));
            let (w, h) = ((a[0] - b[0]).abs(), (a[1] - b[1]).abs());
            assert!(w > h, "wider than tall as displayed, turned {degrees}");
            assert!(((a[0] + b[0]) / 2.0 - 200.0).abs() < 0.1 && ((a[1] + b[1]) / 2.0 - 150.0).abs() < 0.1, "centred, turned {degrees}");
            let bytes = s.save_bytes(id).unwrap();
            let d = saved_stamp(bytes.clone());
            assert!(d.contains(b"AP"), "a drawing of its own");
            assert_eq!(text(&d, b"PCByLine").as_deref(), Some("By Zoë at 10:13 pm, 14 Nov 2023"));
            assert_eq!(text(&d, b"T").as_deref(), Some("Zoë"));
            // As displayed it is the stamp of an unturned page: a sideways one, squeezed into the same box, isn't.
            let shown = Shown::new(bytes, [a[0].min(b[0]), a[1].min(b[1]), w, h]);
            let upright = upright.get_or_insert_with(|| shown.clone());
            let moved = shown.differs(upright);
            assert!(moved < 0.02, "upright as displayed, turned {degrees}, own words: {own}: {moved} of it differs");
            s.undo(id).unwrap();
            assert!(s.get(id).unwrap().info.annotations.is_empty());
        }
    }
}

#[test]
fn every_company_stamp_is_signed_and_wide_enough_for_an_ordinary_name() {
    let mut s = session();
    let id = blank(&mut s, 0);
    let info = s.get(id).unwrap().info.pages[0].clone();
    for kind in StampKind::ALL.into_iter().filter(|k| k.group() == StampGroup::Trilogy) {
        let by = s.stamp_signature("Alexandra Montgomery", true, true, true);
        let line = by.clone().unwrap();
        s.apply(id, builtin_edit(&info, 0, [200.0, 300.0], kind, by, "Alexandra Montgomery")).unwrap();
        let r = s.get(id).unwrap().info.annotations.last().unwrap().rect;
        assert!(f64::from(r[2] - r[0]) > pdfcraft_engine::annot_text::text_width(&line, 9.0), "{kind:?}: the line is not squeezed");
    }
}

#[test]
fn a_set_brings_words_and_pictures_and_loading_it_again_adds_nothing() {
    let mine = vec![words("Checked"), picture("Logo", 20)];
    let file = write_set(&mine).unwrap();
    let mut theirs = vec![words("Hold")];
    assert_eq!(add_stamps(&mut theirs, read_set(&file).unwrap()), Ok(2));
    assert_eq!(theirs[1..], mine[..]);
    assert_eq!(add_stamps(&mut theirs, read_set(&file).unwrap()), Ok(0));
    assert_eq!(theirs.len(), 3);
    // The same stamp twice in one file is one stamp.
    let twice = write_set(&[words("Twice"), words("Twice")]).unwrap();
    assert_eq!(add_stamps(&mut theirs, read_set(&twice).unwrap()), Ok(1));
    // One changed since is another stamp: the person's own is never replaced.
    let mut other = picture("Logo", 20);
    other.line = None;
    assert_eq!(add_stamps(&mut theirs, vec![other]), Ok(1));
}

#[test]
fn a_bad_set_is_refused_whole_with_the_reason() {
    let good = write_set(&[words("Checked"), picture("Logo", 20)]).unwrap();
    assert_eq!(read_set(&good[..good.len() / 2]), Err(StampError::Damaged), "cut short");
    assert_eq!(read_set(b""), Err(StampError::NotASet));
    assert_eq!(read_set(b"%PDF-1.7"), Err(StampError::NotASet));
    assert_eq!(read_set(br#"{"markup_tools": []}"#), Err(StampError::NotASet));
    assert_eq!(read_set("[".repeat(200_000).as_bytes()), Err(StampError::NotASet));
    assert_eq!(read_set(br#"{"trilogy_stamp_set": 2, "stamps": []}"#), Err(StampError::Newer));
    assert_eq!(read_set(br#"{"trilogy_stamp_set": 1, "stamps": []}"#), Err(StampError::Empty));
    assert_eq!(read_set(br#"{"trilogy_stamp_set": 1}"#), Err(StampError::Damaged));
    assert_eq!(read_set(&vec![b' '; MAX_SET_BYTES + 1]), Err(StampError::TooLarge));

    // One bad stamp among good ones refuses the file and names the stamp.
    let with = |change: &dyn Fn(&mut Value)| {
        let mut v: Value = serde_json::from_slice(&good).unwrap();
        change(&mut v["stamps"]);
        read_set(v.to_string().as_bytes())
    };
    type Change = (&'static str, fn(&mut Value));
    let damaged: [Change; 11] = [
        ("words of the wrong type", |s| s[0]["words"] = json!(7)),
        ("no words at all", |s| s[0]["words"]["words"] = json!("  ")),
        ("endless words", |s| s[0]["words"]["words"] = json!("x".repeat(61))),
        ("a line break in the words", |s| s[0]["words"]["words"] = json!("a\nb")),
        ("a colour out of range", |s| s[0]["words"]["color"] = json!([9, 0, 0])),
        ("no name", |s| s[0]["name"] = json!("")),
        ("an endless category", |s| s[1]["category"] = json!("x".repeat(100_000))),
        ("an endless line", |s| s[1]["line"] = json!("x".repeat(201))),
        ("a picture that isn't base64", |s| s[1]["data"] = json!("@@@")),
        ("a picture that isn't one", |s| s[1]["data"] = json!("bm90IGEgcGljdHVyZQ==")),
        ("no picture", |s| s[1]["data"] = json!("")),
    ];
    for (why, change) in damaged {
        assert!(matches!(with(&change), Err(StampError::Damaged | StampError::Stamp { .. })), "{why}");
    }
    let named = with(&|s| s[1]["data"] = json!("bm90IGEgcGljdHVyZQ==")).unwrap_err().to_string();
    assert!(named.contains("Logo"), "{named}");
    let many = |s: &mut Value| *s = Value::Array(vec![s[0].clone(); MAX_STAMPS + 1]);
    assert_eq!(with(&many), Err(StampError::TooMany));
}

#[test]
fn a_library_without_room_is_left_as_it_was() {
    let mut library: Vec<CustomStamp> = (0..MAX_STAMPS - 1).map(|i| words(&format!("Stamp {i}"))).collect();
    let before = library.clone();
    assert_eq!(add_stamps(&mut library, vec![words("One"), words("Two")]), Err(StampError::TooMany));
    assert_eq!(library, before);
    assert_eq!(add_stamps(&mut library, vec![words("One")]), Ok(1));
}

/// Stamps that load and fill the room there is to the last byte.
fn full() -> Vec<CustomStamp> {
    // A picture's file may be longer than the picture needs.
    let padded = |name: String, len: usize| {
        let mut data = picture(&name, 1).data.to_vec();
        data.resize(len, 0);
        CustomStamp { data: Arc::new(data), ..picture(&name, 1) }
    };
    let mut library: Vec<CustomStamp> = Vec::new();
    while MAX_STORED_BYTES - stored_size(&library) > 1000 {
        let room = MAX_STORED_BYTES - stored_size(&library) - 600;
        library.push(padded(format!("Plan {}", library.len()), MAX_PICTURE_BYTES.min(room / 4 * 3)));
    }
    let short = MAX_STORED_BYTES - stored_size(&library);
    let last = library.last_mut().unwrap();
    let line = last.line.get_or_insert_default();
    let in_line = short.min(150);
    line.push_str(&"x".repeat(in_line));
    last.file.push_str(&"x".repeat(short - in_line));
    assert_eq!(stored_size(&library), MAX_STORED_BYTES);
    library
}

#[test]
fn a_set_that_fills_the_room_is_saved_and_loaded_and_one_byte_more_is_refused() {
    let library = full();
    let saved = write_what_fits(&library).unwrap();
    assert!(saved.left_out.is_empty() && saved.file.len() <= MAX_STORED_BYTES + 100, "{} bytes", saved.file.len());
    let mut theirs = Vec::new();
    assert_eq!(add_stamps(&mut theirs, read_set(&saved.file).unwrap()), Ok(library.len()));
    assert!(theirs == library);

    let mut over = library.clone();
    over[0].name.push('x');
    let refused = Err(StampError::TooHeavy(MAX_STORED_BYTES + 1));
    assert_eq!(write_set(&over), refused.clone().map(|()| Vec::new()));
    let mut none = Vec::new();
    assert_eq!(add_stamps(&mut none, over), refused.clone().map(|()| 0));
    assert!(none.is_empty());

    // Every other way to add one is refused too, before anything is added.
    assert!(matches!(add_stamps(&mut theirs, vec![words("One more")]), Err(StampError::TooHeavy(_))));
    assert!(matches!(room_for(&theirs, &picture("Logo", 20)), Err(StampError::TooHeavy(_))));
    for stamp in [words("One more"), picture("Logo", 20)] {
        let why = keep_stamp(&mut theirs, stamp).unwrap_err();
        let most = MAX_STORED_BYTES as f64 / f64::from(1 << 20);
        assert_eq!(why.to_string(), format!("the stamps would take up {:.1} MB, and there is room for {most} MB", most + 0.1));
    }
    assert!(theirs == library, "left as it was");
    theirs.pop();
    let next = theirs.len();
    assert_eq!(keep_stamp(&mut theirs, words("One more")), Ok(next), "deleting one makes room");
}

#[test]
fn nothing_is_saved_that_could_not_be_loaded() {
    assert_eq!(write_set(&[]), Err(StampError::Empty));
    let broken = CustomStamp { data: Arc::new(b"not a picture".to_vec()), ..picture("Broken", 1) };
    assert!(matches!(write_set(&[words("Fine"), broken]), Err(StampError::Stamp { name, .. }) if name == "Broken"));
}

#[test]
fn what_can_be_shared_is_saved_and_the_rest_is_named() {
    let broken = CustomStamp { data: Arc::new(b"not a picture".to_vec()), ..picture("Broken", 1) };
    let saved = write_what_fits(&[words("Fine"), broken.clone(), picture("Logo", 20)]).unwrap();
    assert_eq!(read_set(&saved.file).unwrap(), [words("Fine"), picture("Logo", 20)]);
    let [(name, StampError::Stamp { .. })] = &saved.left_out[..] else { panic!("one left out: {:?}", saved.left_out) };
    assert_eq!(name, "Broken");

    // More than a set holds: the first ones go in, and every other one is named.
    let library: Vec<CustomStamp> = (0..MAX_STAMPS + 3).map(|i| words(&format!("Stamp {i}"))).collect();
    let saved = write_what_fits(&library).unwrap();
    assert_eq!(read_set(&saved.file).unwrap(), library[..MAX_STAMPS]);
    assert_eq!(saved.left_out.len(), 3);
    assert!(saved.left_out.iter().all(|(name, why)| name.starts_with("Stamp 20") && *why == StampError::TooMany));

    assert!(matches!(write_what_fits(&[broken]), Err(StampError::Stamp { .. })), "nothing to save is no file");
    assert_eq!(write_what_fits(&[]), Err(StampError::Empty));
}

#[test]
fn a_library_that_is_already_over_the_limit_still_takes_a_stamp_the_person_makes() {
    let mut library: Vec<CustomStamp> = (0..MAX_STAMPS + 3).map(|i| words(&format!("Stamp {i}"))).collect();
    assert_eq!(keep_stamp(&mut library, words("One more")), Ok(MAX_STAMPS + 3));
}

/// A PNG that says it is `w` by `h` pixels, and holds none of them.
fn hollow_png(w: u32, h: u32) -> Vec<u8> {
    let mut png = pdfcraft_engine::export::encode_png(1, 1, &[0, 0, 0, 255]).unwrap();
    png[16..20].copy_from_slice(&w.to_be_bytes());
    png[20..24].copy_from_slice(&h.to_be_bytes());
    png
}

#[test]
fn a_picture_with_too_many_pixels_is_refused_by_its_size_before_it_is_read() {
    let why = |w, h| CustomStamp { data: Arc::new(hollow_png(w, h)), ..picture("Site plan", 1) }.check().unwrap_err().to_string();
    let huge = why(20_000, 20_000);
    assert!(huge.contains("Site plan") && huge.contains("20000 x 20000 pixels"), "{huge}");
    assert!(why(u32::MAX, u32::MAX).contains("pixels"));
    // An A3 sheet scanned at 600 dpi is let through to be read.
    let scan = why(7_016, 9_921);
    assert!(!scan.contains("9921 pixels"), "{scan}");
}

#[test]
fn letters_a_stamp_cannot_print_are_all_named_once() {
    assert_eq!(unprintable("Łukasz Żółć, Ελένη, Ирина, Zoë"), "");
    assert_eq!(unprintable("张三 and 张 ☃"), "张三☃");
}

#[test]
fn a_set_file_is_read_no_further_than_the_limit() {
    let path = std::env::temp_dir().join(format!("pdfcraft-stamp-set-{}.json", std::process::id()));
    std::fs::write(&path, write_set(&[words("Checked")]).unwrap()).unwrap();
    assert_eq!(read_set_file(&path).unwrap().unwrap(), [words("Checked")]);
    // A sparse file far larger than memory should be read for.
    std::fs::File::create(&path).unwrap().set_len(1 << 34).unwrap();
    assert_eq!(read_set_file(&path).unwrap(), Err(StampError::TooLarge));
    std::fs::remove_file(&path).unwrap();
    assert!(read_set_file(&path).is_err(), "a missing file is the file system's error");
}

#[test]
fn words_are_tidied_and_refused_when_there_are_none_or_too_many() {
    assert_eq!(words("  Checked \n on\tsite ").words.unwrap().words, "Checked on site");
    let make = |text: &str, color| CustomStamp::from_words("Site", StampWords { words: text.into(), color, name: false, date: false, time: false });
    for text in ["", " \n ", &"x".repeat(61)] {
        assert!(make(text, [0.0; 3]).is_err(), "{text:?}");
    }
    assert!(make("Checked", [f64::NAN, 0.0, 0.0]).is_err());
    assert!(CustomStamp::from_words("", StampWords { words: "A".into(), color: [0.0; 3], name: false, date: false, time: false }).is_err());
    let pale = make("Checked", [1.0, 1.0, 0.0]).unwrap().words.unwrap();
    assert_ne!(pale.ink(), pale.color, "too pale to read as it is");
}
