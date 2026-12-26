// SPDX-License-Identifier: GPL-3.0-or-later
//! The Typst library, given one layout file, the document as JSON and the logo. It has
//! no packages, no file system and no network.

use std::collections::BTreeSet;
use std::sync::OnceLock;

use base64::Engine as _;
use serde_json::json;
use typst::diag::{FileError, FileResult};
use typst::foundations::{Bytes, Datetime, Smart};
use typst::layout::{Frame, FrameItem, PagedDocument};
use typst::syntax::{FileId, Source, VirtualPath};
use typst::text::{Font, FontBook};
use typst::utils::LazyHash;
use typst::{Library, LibraryExt, World};
use typst_kit::fonts::{FontSearcher, FontSlot};
use typst_pdf::{PdfOptions, PdfStandard, PdfStandards};

use crate::colour;
use crate::doc::Doc;

const LAYOUT: &str = include_str!("report.typ");
const MARK: &[u8] = include_bytes!("mark.svg");
pub(crate) const FONTS: [&[u8]; 6] = [
    include_bytes!("../fonts/Figtree-Regular.ttf"),
    include_bytes!("../fonts/Figtree-Medium.ttf"),
    include_bytes!("../fonts/Figtree-SemiBold.ttf"),
    include_bytes!("../fonts/Figtree-Bold.ttf"),
    include_bytes!("../fonts/Outfit-Light.ttf"),
    include_bytes!("../fonts/Outfit-SemiBold.ttf"),
];

/// Tried in this order for writing the bundled fonts don't have: clear sans serif faces
/// that come with Linux, Windows and macOS. After these, any font that has the letter.
const FALLBACK: [&str; 24] = [
    "Noto Sans",
    "Noto Sans Devanagari",
    "Noto Sans Arabic",
    "Noto Sans Hebrew",
    "Noto Sans Thai",
    "Noto Sans Bengali",
    "Noto Sans Tamil",
    "Noto Sans CJK JP",
    "Noto Sans JP",
    "Segoe UI",
    "Nirmala UI",
    "Yu Gothic UI",
    "Microsoft YaHei UI",
    "Malgun Gothic",
    "Leelawadee UI",
    "Helvetica Neue",
    "Kohinoor Devanagari",
    "Geeza Pro",
    "Hiragino Sans",
    "PingFang SC",
    "Apple SD Gothic Neo",
    "Noto Color Emoji",
    "Segoe UI Emoji",
    "Apple Color Emoji",
];

/// Fonts to draw with: the bundled ones, or those and what this computer has.
pub(crate) struct Fonts {
    book: LazyHash<FontBook>,
    own: Vec<Font>,
    system: Vec<FontSlot>,
}

fn own() -> &'static Fonts {
    static OWN: OnceLock<Fonts> = OnceLock::new();
    OWN.get_or_init(|| {
        let own: Vec<Font> = FONTS
            .iter()
            .flat_map(|f| Font::iter(Bytes::new(*f)))
            .collect();
        Fonts {
            book: LazyHash::new(FontBook::from_fonts(&own)),
            own,
            system: vec![],
        }
    })
}

/// Read once, the first time a report has writing the bundled fonts don't.
fn all() -> &'static Fonts {
    static ALL: OnceLock<Fonts> = OnceLock::new();
    ALL.get_or_init(|| {
        let own = own().own.clone();
        let mut book = FontBook::from_fonts(&own);
        let found = FontSearcher::new().search();
        for i in 0..found.fonts.len() {
            if let Some(info) = found.book.info(i) {
                book.push(info.clone());
            }
        }
        Fonts {
            book: LazyHash::new(book),
            own,
            system: found.fonts,
        }
    })
}

/// Whether the bundled fonts have every letter.
fn covered(text: &str) -> bool {
    // The body font decides: titles fall back to it for the few signs Outfit hasn't.
    own().own[..1].iter().any(|f| {
        text.chars()
            .all(|c| c.is_control() || invisible(c) || f.info().coverage.contains(c as u32))
    })
}

/// Marks that steer the text around them and are never drawn.
fn invisible(c: char) -> bool {
    matches!(c, '\u{200b}'..='\u{200f}' | '\u{2060}' | '\u{2066}'..='\u{2069}' | '\u{feff}')
}

/// Scripts with marks above and below that need taller lines.
fn tall(s: &str) -> bool {
    s.chars()
        .any(|c| matches!(c as u32, 0x0590..=0x0fff | 0x1780..=0x17ff | 0xfb1d..=0xfdff | 0xfe70..=0xfefc))
}

struct Paper {
    library: &'static LazyHash<Library>,
    fonts: &'static Fonts,
    main: Source,
    data: Bytes,
    logo: Option<(String, Bytes)>,
}

impl World for Paper {
    fn library(&self) -> &LazyHash<Library> {
        self.library
    }
    fn book(&self) -> &LazyHash<FontBook> {
        &self.fonts.book
    }
    fn main(&self) -> FileId {
        self.main.id()
    }
    fn source(&self, id: FileId) -> FileResult<Source> {
        if id == self.main.id() {
            Ok(self.main.clone())
        } else {
            Err(FileError::AccessDenied)
        }
    }
    fn file(&self, id: FileId) -> FileResult<Bytes> {
        let path = id.vpath().as_rootless_path().to_string_lossy();
        match path.as_ref() {
            "data.json" => Ok(self.data.clone()),
            "mark.svg" => Ok(Bytes::new(MARK)),
            p => match &self.logo {
                Some((name, b)) if name == p => Ok(b.clone()),
                _ => Err(FileError::AccessDenied),
            },
        }
    }
    fn font(&self, i: usize) -> Option<Font> {
        match i.checked_sub(self.fonts.own.len()) {
            None => self.fonts.own.get(i).cloned(),
            Some(i) => self.fonts.system.get(i)?.get(),
        }
    }
    fn today(&self, _: Option<i64>) -> Option<Datetime> {
        None
    }
}

/// A report laid out on pages.
pub struct Pages {
    doc: PagedDocument,
    /// Characters no font on this computer has: they show as an empty box.
    pub missing: Vec<char>,
}

fn walk(frame: &Frame, missing: &mut BTreeSet<char>) {
    for (_, item) in frame.items() {
        match item {
            FrameItem::Group(g) => walk(&g.frame, missing),
            FrameItem::Text(t) => {
                for g in t.glyphs.iter().filter(|g| g.id == 0) {
                    missing.extend(
                        t.text[g.range()]
                            .chars()
                            .filter(|c| !c.is_whitespace() && !invisible(*c)),
                    );
                }
            }
            _ => {}
        }
    }
}

/// Lay the document out. An error is a fault in the layout, never in the words.
pub fn lay_out(doc: &Doc) -> Result<Pages, String> {
    static LIBRARY: OnceLock<LazyHash<Library>> = OnceLock::new();
    let accent = colour::accent(&doc.brand.accent);
    let logo = doc.brand.logo.as_ref().and_then(|l| {
        let b = base64::engine::general_purpose::STANDARD
            .decode(&l.data)
            .ok()?;
        Some((format!("logo.{}", l.ext), Bytes::new(b)))
    });
    let mut data = serde_json::to_value(doc).map_err(|e| e.to_string())?;
    let own_letters = covered(&doc_text(&data));
    data["brand"] = json!({
        "name": doc.brand.name,
        "accent": accent,
        "words": colour::words(&accent),
        "tint": colour::tint(&accent),
        "pale": colour::pale(&accent),
        "logo": logo.as_ref().map_or("", |_| doc.brand.logo.as_ref().map_or("", |l| &l.ext)),
    });
    data["fallback"] = if own_letters {
        json!([])
    } else {
        json!(FALLBACK.map(str::to_lowercase))
    };
    data["tall"] = tall(&doc.client).into();
    for (i, s) in doc.sites.iter().enumerate() {
        data["sites"][i]["tall"] = tall(&s.name).into();
    }
    let paper = Paper {
        library: LIBRARY.get_or_init(|| LazyHash::new(Library::default())),
        fonts: if own_letters { own() } else { all() },
        main: Source::new(
            FileId::new(None, VirtualPath::new("report.typ")),
            LAYOUT.into(),
        ),
        data: Bytes::from_string(data.to_string()),
        logo,
    };
    let done = typst::compile::<PagedDocument>(&paper);
    // What the last few previews worked out stays, so a changed word is quick.
    typst::comemo::evict(4);
    let doc = done.output.map_err(|errors| {
        errors
            .iter()
            .map(|e| {
                use typst::WorldExt;
                let line = paper
                    .range(e.span)
                    .map(|r| LAYOUT[..r.start].matches('\n').count() + 1);
                format!("{} (report.typ:{})", e.message, line.unwrap_or(0))
            })
            .collect::<Vec<_>>()
            .join("; ")
    })?;
    let mut missing = BTreeSet::new();
    for p in &doc.pages {
        walk(&p.frame, &mut missing);
    }
    Ok(Pages {
        doc,
        missing: missing.into_iter().collect(),
    })
}

/// Every string in the document, joined.
fn doc_text(v: &serde_json::Value) -> String {
    match v {
        serde_json::Value::String(s) => s.clone(),
        serde_json::Value::Array(a) => a.iter().map(doc_text).collect(),
        serde_json::Value::Object(o) => o.values().map(doc_text).collect(),
        _ => String::new(),
    }
}

impl Pages {
    pub fn count(&self) -> usize {
        self.doc.pages.len()
    }

    /// Each page as an SVG picture, its letters drawn as shapes.
    pub fn svgs(&self) -> Vec<String> {
        self.doc.pages.iter().map(typst_svg::svg).collect()
    }

    /// The same pages as a PDF: tagged for screen readers, to PDF/UA-1 when it can be
    /// (a letter no font has, for one, rules that out).
    pub fn pdf(&self) -> Result<Vec<u8>, String> {
        let make = |standards: &[PdfStandard]| {
            let options = PdfOptions {
                ident: Smart::Auto,
                standards: PdfStandards::new(standards).map_err(|e| e.to_string())?,
                ..Default::default()
            };
            typst_pdf::pdf(&self.doc, &options).map_err(|e| {
                e.iter()
                    .map(|e| e.message.to_string())
                    .collect::<Vec<_>>()
                    .join("; ")
            })
        };
        make(&[PdfStandard::Ua_1]).or_else(|_| make(&[]))
    }

    #[cfg(test)]
    pub(crate) fn accessible(&self) -> Result<(), String> {
        let options = PdfOptions {
            standards: PdfStandards::new(&[PdfStandard::Ua_1]).map_err(|e| e.to_string())?,
            ..Default::default()
        };
        typst_pdf::pdf(&self.doc, &options)
            .map(|_| ())
            .map_err(|e| format!("{e:?}"))
    }

    /// Every piece of text on each page: the words, and where they start and end, in points.
    /// A picture has no words.
    #[cfg(test)]
    pub(crate) fn placed(&self) -> Vec<Vec<(String, f64, f64, f64)>> {
        fn text(f: &Frame, x: f64, y: f64, out: &mut Vec<(String, f64, f64, f64)>) {
            for (at, i) in f.items() {
                let (x, y) = (x + at.x.to_pt(), y + at.y.to_pt());
                match i {
                    FrameItem::Group(g) => text(&g.frame, x, y, out),
                    FrameItem::Text(t) => {
                        out.push((t.text.to_string(), x, y, x + t.width().to_pt()));
                    }
                    FrameItem::Image(_, size, _) => {
                        out.push((String::new(), x, y, x + size.x.to_pt()));
                    }
                    _ => {}
                }
            }
        }
        let pages = self.doc.pages.iter().map(|p| {
            let mut all = vec![];
            text(&p.frame, 0.0, 0.0, &mut all);
            all
        });
        pages.collect()
    }

    #[cfg(test)]
    pub(crate) fn size(&self) -> (f64, f64) {
        let s = self.doc.pages[0].frame.size();
        (s.x.to_pt(), s.y.to_pt())
    }
}
