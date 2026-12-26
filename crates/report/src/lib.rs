// SPDX-License-Identifier: GPL-3.0-or-later
//! Client reports: one [`Doc`] in, a PDF, its preview and a web page out. The PDF and
//! the preview are the same laid out pages, so they can't differ. Nothing here reads
//! the network, and the fonts come with the app.

pub mod colour;
pub mod doc;
mod engine;
pub mod facts;
mod html;
pub mod logo;
mod money;
mod tidy;
pub mod words;

pub use doc::Doc;
pub use engine::{Pages, lay_out};
pub use html::html;

/// The first page of a made-up report, as an SVG picture, with its own branding or this one.
pub fn example(branding: Option<facts::Branding>) -> Result<String, String> {
    #[derive(serde::Deserialize)]
    struct Example {
        facts: facts::Facts,
        choices: facts::Choices,
        branding: facts::Branding,
    }
    let e: Example = serde_json::from_str(include_str!("../tests/facts/base.json"))
        .map_err(|e| e.to_string())?;
    let pages = lay_out(&words::write(
        &e.facts,
        &e.choices,
        &branding.unwrap_or(e.branding),
    ))?;
    pages.svgs().into_iter().next().ok_or_else(String::new)
}

#[cfg(test)]
mod tests;
