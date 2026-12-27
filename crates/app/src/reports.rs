// SPDX-License-Identifier: GPL-3.0-or-later
//! The Reports page: one report is open at a time. It is read once, then drawn again
//! after each change; the window fetches only the pages that came out differently.

use std::hash::{DefaultHasher, Hash, Hasher};
use std::sync::{Arc, Mutex};

use monks_core::Core;
use monks_core::connect::SiteError;
use monks_core::report::{Opened, Past, ReportAsk, Saved};
use monks_report::colour;
use monks_report::doc::Logo;
use monks_report::facts::{Branding, Choices};
use monks_report::words::{self, Live, Miss};
use serde::{Deserialize, Serialize};
use serde_json::json;
use tauri::{AppHandle, Emitter, State};

use super::{AppCore, Res, core};
use monks_core::paths;

#[derive(Default)]
pub struct OpenReport(Mutex<Slot>);

#[derive(Default)]
struct Slot {
    /// Counts up with each report opened, so a late answer about the last one is told apart.
    id: u64,
    report: Option<Arc<Opened>>,
    pages: Vec<(String, String)>,
}

/// What a person changed.
#[derive(Deserialize)]
pub struct Edits {
    choices: Choices,
    branding: Branding,
}

#[derive(Serialize)]
pub struct View {
    id: u64,
    ask: ReportAsk,
    client: Option<String>,
    sites: Vec<String>,
    parts: Vec<Live>,
    misses: Vec<Miss>,
    /// (figure, in the last report of this month, now).
    changed: Vec<(String, String, String)>,
    /// (site, what): its files differ from WordPress.org's copies. Not in the report.
    differs: Vec<(String, String)>,
    choices: Choices,
    branding: Branding,
    own: bool,
}

#[derive(Serialize)]
pub struct Drawn {
    /// One name per page. A page that didn't change keeps its name.
    pages: Vec<String>,
    /// Letters no font on this computer has.
    missing: String,
    /// The accent colour made dark enough for words, when it had to be.
    darker: Option<String>,
    /// The summary, for a screen reader: the pages are pictures.
    summary: Vec<String>,
}

fn gone() -> String {
    "That report isn't open any more.".into()
}

fn said(e: SiteError) -> String {
    e.to_string()
}

async fn blocking<T: Send + 'static>(f: impl FnOnce() -> Res<T> + Send + 'static) -> Res<T> {
    tauri::async_runtime::spawn_blocking(f)
        .await
        .map_err(|e| e.to_string())?
}

impl OpenReport {
    fn opened(&self, id: u64) -> Res<Arc<Opened>> {
        let s = self.0.lock().expect("no panics while held");
        s.report.clone().filter(|_| s.id == id).ok_or_else(gone)
    }
}

/// Read the sites of a report. `again`: the past report to make once more.
#[tauri::command]
pub async fn report_open(
    app: AppHandle,
    state: State<'_, AppCore>,
    open: State<'_, OpenReport>,
    ask: ReportAsk,
    again: Option<i64>,
) -> Res<View> {
    let core = core(&state)?;
    let o = core
        .report_open(&ask, again, move |site, what| {
            let _ = app.emit("report-reading", json!({ "site": site, "what": what }));
        })
        .await
        .map_err(said)?;
    let mut s = open.0.lock().expect("no panics while held");
    s.id += 1;
    s.pages.clear();
    let view = View {
        id: s.id,
        ask: o.ask.clone(),
        client: o.client.as_ref().map(|c| c.name.clone()),
        sites: o.facts.sites.iter().map(|s| s.name.clone()).collect(),
        parts: words::live(&o.facts),
        misses: words::misses(&o.facts),
        changed: o.changed.clone(),
        differs: words::differs(&o.facts),
        choices: o.choices.clone(),
        branding: o.branding.clone(),
        own: o.own,
    };
    s.report = Some(Arc::new(o));
    Ok(view)
}

/// Lay the report out with what was changed, and keep it for next month when `keep`.
#[tauri::command]
pub async fn report_draw(
    state: State<'_, AppCore>,
    open: State<'_, OpenReport>,
    id: u64,
    edits: Edits,
    keep: bool,
) -> Res<Drawn> {
    let (core, o) = (core(&state)?, open.opened(id)?);
    let (drawn, pages) = blocking(move || {
        let Edits { choices, branding } = edits;
        if keep {
            core.report_keep(&o.ask, &choices, &branding)
                .map_err(said)?;
        }
        draw(&o, &choices, &branding)
    })
    .await?;
    let mut s = open.0.lock().expect("no panics while held");
    if s.id != id {
        return Err(gone());
    }
    s.pages = pages;
    Ok(drawn)
}

fn draw(o: &Opened, c: &Choices, b: &Branding) -> Res<(Drawn, Vec<(String, String)>)> {
    let doc = words::write(&o.facts, c, b);
    let laid = monks_report::lay_out(&doc)?;
    let pages: Vec<(String, String)> = laid
        .svgs()
        .into_iter()
        .map(|svg| {
            let mut h = DefaultHasher::new();
            svg.hash(&mut h);
            (format!("{:016x}", h.finish()), svg)
        })
        .collect();
    let accent = colour::accent(&b.accent);
    let dark = colour::words(&accent);
    let drawn = Drawn {
        pages: pages.iter().map(|p| p.0.clone()).collect(),
        missing: laid.missing.iter().collect(),
        darker: (dark != accent).then_some(dark),
        summary: doc.summary_lines(),
    };
    Ok((drawn, pages))
}

/// One page as an SVG picture.
#[tauri::command]
pub fn report_page(open: State<'_, OpenReport>, id: u64, page: String) -> Res<String> {
    let s = open.0.lock().expect("no panics while held");
    s.pages
        .iter()
        .find(|p| s.id == id && p.0 == page)
        .map(|p| p.1.clone())
        .ok_or_else(gone)
}

/// Save it as a PDF and a web page: in Downloads, or in Documents.
#[tauri::command]
pub async fn report_save(
    state: State<'_, AppCore>,
    open: State<'_, OpenReport>,
    id: u64,
    edits: Edits,
    documents: bool,
) -> Res<Saved> {
    let (core, o) = (core(&state)?, open.opened(id)?);
    blocking(move || {
        let dir = if documents {
            paths::documents()
        } else {
            paths::downloads()
        };
        let dir = dir.map_err(|e| e.to_string())?;
        core.report_save(&o, &edits.choices, &edits.branding, &dir)
            .map_err(said)
    })
    .await
}

#[tauri::command]
pub fn reports_list(state: State<'_, AppCore>) -> Res<Vec<Past>> {
    core(&state)?.reports().map_err(said)
}

/// Give a client their own branding, or everyone's again. Returns what they have now.
#[tauri::command]
pub fn report_own_branding(state: State<'_, AppCore>, client: i64, own: bool) -> Res<Branding> {
    core(&state)?.report_own_branding(client, own).map_err(said)
}

/// `data` is the picked file as base64; without it the logo goes.
#[tauri::command]
pub async fn report_logo(
    state: State<'_, AppCore>,
    client: Option<i64>,
    data: Option<String>,
) -> Res<Option<Logo>> {
    let core: Arc<Core> = core(&state)?;
    blocking(move || {
        let file = data
            .map(|d| monks_core::media::decode_file(&d))
            .transpose()
            .map_err(said)?;
        core.report_logo(client, file.as_deref()).map_err(said)
    })
    .await
}

/// The first page of an example, to show what a report is before there is a client.
/// `branding`: a person trying their own name, colour and logo on it.
#[tauri::command]
pub async fn report_example(branding: Option<Branding>) -> Res<String> {
    blocking(move || monks_report::example(branding)).await
}

/// The branding every client's report starts from, with its logo.
#[tauri::command]
pub fn report_branding(state: State<'_, AppCore>) -> Res<Branding> {
    let (branding, _) = core(&state)?.report_branding(None).map_err(said)?;
    Ok(branding)
}
