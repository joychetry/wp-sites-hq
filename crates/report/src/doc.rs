// SPDX-License-Identifier: GPL-3.0-or-later
//! What a report says, ready to lay out: every sentence, figure and chart point is
//! already decided. The PDF, the preview and the web page are all drawn from this.

use serde::{Deserialize, Serialize};

/// A stretch of text in one style.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Run {
    pub t: String,
    pub bold: bool,
    pub soft: bool,
    /// In the brand's colour.
    pub accent: bool,
    /// Where it links to: an http(s) or mailto address, or nothing.
    pub href: String,
}

pub type Rich = Vec<Run>;

pub fn text(t: impl Into<String>) -> Run {
    Run {
        t: t.into(),
        ..Default::default()
    }
}

pub fn bold(t: impl Into<String>) -> Run {
    Run {
        bold: true,
        ..text(t)
    }
}

pub fn soft(t: impl Into<String>) -> Run {
    Run {
        soft: true,
        ..text(t)
    }
}

pub fn plain(r: &[Run]) -> String {
    r.iter().map(|r| r.t.as_str()).collect()
}

/// How checks went on one day.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Day {
    Up,
    Down,
    None,
    /// The month isn't over: this day is still to come.
    Later,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Part {
    /// The first page's summary.
    Lead {
        lines: Vec<Rich>,
    },
    Say {
        runs: Rich,
    },
    Words {
        runs: Rich,
    },
    /// One bar a day.
    Strip {
        days: Vec<Day>,
        sub: String,
        /// What a dark bar means this month.
        down: String,
        alt: String,
    },
    Line {
        /// Day of the month and seconds, only for days that were measured.
        points: Vec<(u32, f64)>,
        days: u32,
        before: Option<f64>,
        #[serde(rename = "before-name")]
        before_name: String,
        #[serde(rename = "before-text")]
        before_text: String,
        #[serde(rename = "last-name")]
        last_name: String,
        #[serde(rename = "last-text")]
        last_text: String,
        alt: String,
    },
    Problem {
        title: String,
        plain: String,
        /// `None` for something that is neither open nor fixed, like an update put back.
        open: Option<bool>,
        state: Rich,
    },
    Note {
        text: String,
    },
    Next {
        title: String,
        why: String,
    },
    Method {
        what: String,
        how: String,
    },
    Made,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Cell {
    #[default]
    Empty,
    Text {
        runs: Rich,
        small: String,
        /// "open", "fixed" or nothing: the shape before the words.
        mark: String,
    },
    Version {
        from: String,
        to: String,
    },
}

impl Cell {
    pub fn of(r: Run) -> Self {
        Cell::Text {
            runs: vec![r],
            small: String::new(),
            mark: String::new(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Table {
    /// updates, outages, posts, compare, searches or glance: its columns.
    pub kind: String,
    pub head: Vec<String>,
    pub rows: Vec<Vec<Cell>>,
}

/// A title in the left column and its parts in the right one.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Section {
    pub title: String,
    /// A page can break between groups, never inside one.
    pub groups: Vec<Vec<Part>>,
    pub table: Option<Table>,
    /// Never split over two pages.
    pub whole: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Value {
    pub t: String,
    pub big: bool,
}

/// One line of the month in figures.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Figure {
    pub name: String,
    pub value: Vec<Value>,
    /// The month before, in words.
    pub before: String,
}

/// Every site on one page, when there are many.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Glance {
    pub say: Rich,
    pub head: Vec<String>,
    /// The last one is the total.
    pub rows: Vec<Vec<Cell>>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct SiteDoc {
    pub name: String,
    pub address: Rich,
    pub sections: Vec<Section>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Brand {
    pub name: String,
    /// "#1f6feb": the band.
    pub accent: String,
    pub logo: Option<Logo>,
}

/// A checked logo: `crate::logo::clean` is the only way in.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Logo {
    /// svg, png or jpg.
    pub ext: String,
    /// The file, as base64.
    pub data: String,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Doc {
    /// The PDF's own title.
    pub title: String,
    pub client: String,
    pub month: String,
    pub covers: String,
    pub letter: bool,
    pub brand: Brand,
    pub summary: Section,
    pub figures: Vec<Figure>,
    pub note: Option<Section>,
    pub glance: Option<Glance>,
    pub sites: Vec<SiteDoc>,
    /// The last page: suggestions, how it was measured, questions.
    pub back: Vec<Section>,
    /// The foot of every page.
    pub foot: String,
}

impl Doc {
    /// The first page's summary, a sentence or two a line.
    pub fn summary_lines(&self) -> Vec<String> {
        let parts = self.summary.groups.iter().flatten();
        let lines = parts.filter_map(|p| match p {
            Part::Lead { lines } => Some(lines),
            _ => None,
        });
        lines.flatten().map(|l| plain(l)).collect()
    }
}
