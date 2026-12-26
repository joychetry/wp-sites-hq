// SPDX-License-Identifier: GPL-3.0-or-later
//! Draws a report from its facts, choices and branding as JSON:
//! cargo run -p monks-report --example draw -- crates/report/tests/facts/base.json out/name
use std::time::Instant;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let [from, to] = &args[..] else {
        return Err("draw <facts.json> <out/name>".into());
    };
    let v: serde_json::Value = serde_json::from_slice(&std::fs::read(from)?)?;
    let doc = monks_report::words::write(
        &serde_json::from_value(v["facts"].clone())?,
        &serde_json::from_value(v["choices"].clone())?,
        &serde_json::from_value(v["branding"].clone())?,
    );
    let at = Instant::now();
    let pages = monks_report::lay_out(&doc)?;
    let laid = at.elapsed();
    let svgs = pages.svgs();
    let drawn = at.elapsed();
    std::fs::write(format!("{to}.pdf"), pages.pdf()?)?;
    std::fs::write(format!("{to}.html"), monks_report::html(&doc))?;
    for (i, s) in svgs.iter().enumerate() {
        std::fs::write(format!("{to}-{}.svg", i + 1), s)?;
    }
    println!(
        "{} pages, laid out in {laid:?}, drawn by {drawn:?}, saved by {:?}, no font has {:?}",
        pages.count(),
        at.elapsed(),
        pages.missing
    );
    Ok(())
}
