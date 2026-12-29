// SPDX-License-Identifier: GPL-3.0-or-later
//! Two pictures of a page, and how much of it changed. Blocks of 8 by 8 pixels are compared by
//! their average colour. What differs between two pictures from before the change (a slider, an
//! advert) moves by itself and is left out, with a block around it.

use std::io::Cursor;

use serde::{Deserialize, Serialize};

pub const WIDTH: usize = 1280;
pub const HEIGHT: usize = 2400;
const BLOCK: usize = 8;
const COLS: usize = WIDTH / BLOCK;
const ROWS: usize = HEIGHT / BLOCK;
/// Average colours this close are the same.
const CLOSE: i32 = 8;
/// Under this share of what is on the page, it looks the same; over the other, different. A menu can be
/// one part in a hundred, so "the same" ends well below that.
const SAME: f64 = 0.2;
const DIFFERENT: f64 = 10.0;
/// What was there and is gone counts for more than what changed: a lost menu is a small part of a page.
const GONE: usize = 10;
/// The furthest a page is looked for when something above it grew or went.
const FURTHEST: usize = 1200;
/// Rows are compared in cells this wide to find out how far a page moved.
const CELL: usize = 32;
const CELLS: usize = WIDTH / CELL;
/// Changed parts named in one comparison.
const MOST_AREAS: usize = 40;

/// A picture of the size the browser is asked for.
#[derive(Clone)]
pub struct Picture {
    /// Three bytes for each pixel.
    rgb: Vec<u8>,
}

/// Why a file isn't a picture of a page.
#[derive(Debug, PartialEq, Eq)]
pub enum Bad {
    Unreadable,
    Size,
    OneColour,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Looks {
    Same,
    Small,
    Different,
}

impl Looks {
    pub fn of(percent: f64) -> Self {
        match percent {
            p if p < SAME => Looks::Same,
            p if p <= DIFFERENT => Looks::Small,
            _ => Looks::Different,
        }
    }
}

/// A changed part, in pixels: left, top, width and height in each picture.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Area {
    pub before: [usize; 4],
    pub after: [usize; 4],
}

#[derive(Debug, Clone, PartialEq)]
pub struct Difference {
    /// Of the blocks with something in them, what is gone counted [`GONE`] times. 100 at most.
    pub percent: f64,
    pub areas: Vec<Area>,
}

impl Difference {
    /// The page is gone: nothing but one colour is left of it.
    pub fn everything() -> Self {
        let all = [0, 0, WIDTH, HEIGHT];
        Self {
            percent: 100.0,
            areas: vec![Area {
                before: all,
                after: all,
            }],
        }
    }
}

impl Picture {
    #[cfg(test)]
    pub fn at(&self, x: usize, y: usize) -> [u8; 3] {
        let i = (y * WIDTH + x) * 3;
        [self.rgb[i], self.rgb[i + 1], self.rgb[i + 2]]
    }

    /// The size is read before anything is unpacked, so no file can ask for more memory.
    pub fn read(bytes: &[u8]) -> Result<Self, Bad> {
        let unreadable = |_| Bad::Unreadable;
        let limits = png::Limits {
            bytes: 64 * 1024 * 1024,
        };
        let mut d = png::Decoder::new_with_limits(Cursor::new(bytes), limits);
        d.set_transformations(png::Transformations::normalize_to_color8());
        let mut r = d.read_info().map_err(unreadable)?;
        if (r.info().width as usize, r.info().height as usize) != (WIDTH, HEIGHT) {
            return Err(Bad::Size);
        }
        let mut raw = vec![0; r.output_buffer_size().ok_or(Bad::Unreadable)?];
        let frame = r.next_frame(&mut raw).map_err(unreadable)?;
        raw.truncate(frame.buffer_size());
        let rgb: Vec<u8> = match frame.color_type {
            png::ColorType::Rgb => raw,
            png::ColorType::Rgba => raw
                .as_chunks::<4>()
                .0
                .iter()
                .flat_map(|p| [p[0], p[1], p[2]])
                .collect(),
            png::ColorType::Grayscale => raw.iter().flat_map(|&g| [g; 3]).collect(),
            png::ColorType::GrayscaleAlpha => raw
                .as_chunks::<2>()
                .0
                .iter()
                .flat_map(|p| [p[0]; 3])
                .collect(),
            png::ColorType::Indexed => return Err(Bad::Unreadable),
        };
        if rgb.len() != WIDTH * HEIGHT * 3 {
            return Err(Bad::Unreadable);
        }
        let first = [rgb[0], rgb[1], rgb[2]];
        if rgb
            .as_chunks::<3>()
            .0
            .iter()
            .all(|p| p.iter().zip(&first).all(|(a, b)| a.abs_diff(*b) <= 3))
        {
            return Err(Bad::OneColour);
        }
        Ok(Self { rgb })
    }

    /// Written again by this app: nothing but the pixels is kept of what the browser made.
    pub fn png(&self) -> Vec<u8> {
        write(&self.rgb, WIDTH, HEIGHT)
    }

    /// A quarter as wide and high, for a list.
    pub fn small(&self) -> Vec<u8> {
        const BY: usize = 4;
        let (w, h) = (WIDTH / BY, HEIGHT / BY);
        let mut out = Vec::with_capacity(w * h * 3);
        for y in 0..h {
            for x in 0..w {
                out.extend(self.average(x * BY, y * BY, BY, BY).map(|v| v as u8));
            }
        }
        write(&out, w, h)
    }

    fn row(&self, y: usize) -> &[u8] {
        &self.rgb[y * WIDTH * 3..(y + 1) * WIDTH * 3]
    }

    fn average(&self, x: usize, y: usize, w: usize, h: usize) -> [i32; 3] {
        let mut sum = [0i32; 3];
        for y in y..y + h {
            for p in self.row(y)[x * 3..(x + w) * 3].as_chunks::<3>().0 {
                (0..3).for_each(|c| sum[c] += i32::from(p[c]));
            }
        }
        sum.map(|s| s / (w * h) as i32)
    }
}

fn write(rgb: &[u8], width: usize, height: usize) -> Vec<u8> {
    let mut out = Vec::new();
    let mut e = png::Encoder::new(&mut out, width as u32, height as u32);
    e.set_color(png::ColorType::Rgb);
    e.set_depth(png::BitDepth::Eight);
    let mut w = e.write_header().expect("a size that isn't 0, into memory");
    w.write_image_data(rgb)
        .expect("as many bytes as the size says");
    w.finish().expect("into memory");
    out
}

fn far(a: [i32; 3], b: [i32; 3]) -> bool {
    (0..3).any(|c| (a[c] - b[c]).abs() > CLOSE)
}

/// One block: its average colour, and whether there is more in it than that colour.
#[derive(Clone, Copy)]
struct Block {
    average: [i32; 3],
    busy: bool,
}

/// The block at `x`, its rows taken from where `from` says. None: a row has no place in this picture.
fn block(p: &Picture, x: usize, y: usize, from: &impl Fn(usize) -> Option<usize>) -> Option<Block> {
    let (mut sum, mut low, mut high) = ([0i32; 3], [255u8; 3], [0u8; 3]);
    for y in y * BLOCK..(y + 1) * BLOCK {
        let row = p.row(from(y)?);
        for px in row[x * BLOCK * 3..(x + 1) * BLOCK * 3].as_chunks::<3>().0 {
            for c in 0..3 {
                sum[c] += i32::from(px[c]);
                low[c] = low[c].min(px[c]);
                high[c] = high[c].max(px[c]);
            }
        }
    }
    Some(Block {
        average: sum.map(|s| s / (BLOCK * BLOCK) as i32),
        busy: (0..3).any(|c| i32::from(high[c] - low[c]) > CLOSE),
    })
}

/// Which blocks move by themselves: they differ between two pictures of the same page, or touch one that does.
pub fn moving(a: &Picture, b: &Picture) -> Vec<u8> {
    let mut out = vec![0; COLS * ROWS];
    for y in 0..ROWS {
        for x in 0..COLS {
            let of = |p: &Picture| p.average(x * BLOCK, y * BLOCK, BLOCK, BLOCK);
            if !far(of(a), of(b)) {
                continue;
            }
            for y in y.saturating_sub(1)..(y + 2).min(ROWS) {
                for x in x.saturating_sub(1)..(x + 2).min(COLS) {
                    out[y * COLS + x] = 1;
                }
            }
        }
    }
    out
}

/// A pixel row as a few averages, and whether anything is in it to know it by.
struct Row {
    cells: [[i32; 3]; CELLS],
    busy: bool,
}

fn rows(p: &Picture) -> Vec<Row> {
    (0..HEIGHT)
        .map(|y| {
            let cells = std::array::from_fn(|x| p.average(x * CELL, y, CELL, 1));
            Row {
                busy: cells.iter().any(|c| far(*c, cells[0])),
                cells,
            }
        })
        .collect()
}

fn alike(a: &Row, b: &Row) -> bool {
    a.cells.iter().zip(&b.cells).all(|(a, b)| !far(*a, *b))
}

/// Something was added at `at` that pushed the rest of the longer picture `by` down.
#[derive(Clone, Copy)]
struct Shift {
    at: usize,
    by: usize,
}

impl Shift {
    const NONE: Shift = Shift { at: HEIGHT, by: 0 };

    /// Where a row of the longer picture is in the shorter one.
    fn row(self, y: usize) -> Option<usize> {
        match y {
            y if y < self.at => Some(y),
            y if y < self.at + self.by => None,
            y => Some(y - self.by),
        }
    }
}

/// Where and by how much `long` was pushed down against `short`, if it was.
fn shift(short: &[Row], long: &[Row]) -> Option<Shift> {
    // Rows that aren't where they were, a few of them.
    let moved: Vec<usize> = (0..HEIGHT)
        .step_by(3)
        .filter(|&y| long[y].busy && !alike(&short[y], &long[y]))
        .collect();
    // A hundred of them say it as well as all.
    let moved: Vec<usize> = moved
        .iter()
        .step_by(moved.len() / 100 + 1)
        .copied()
        .collect();
    // How many are found that far up, and how badly they fit: the next pixel row is often alike too.
    let found = |by: usize| {
        let there = |&y: &usize| y >= by && alike(&short[y - by], &long[y]);
        let (mut n, mut off) = (0usize, 0i32);
        for y in moved.iter().copied().filter(there) {
            n += 1;
            for (a, b) in short[y - by].cells.iter().zip(&long[y].cells) {
                off += (0..3).map(|c| (a[c] - b[c]).abs()).sum::<i32>();
            }
        }
        (by, n, off)
    };
    let all: Vec<_> = (1..=FURTHEST).map(found).collect();
    let most = all.iter().map(|f| f.1).max()?;
    if most < 5 {
        return None;
    }
    let (by, ..) = all
        .into_iter()
        .filter(|f| f.1 * 5 >= most * 4)
        .min_by_key(|&(_, n, off)| off / n as i32)?;
    // The cut that leaves the fewest rows without their like.
    let differ = |y: usize, s: usize| {
        usize::from((long[y].busy || short[s].busy) && !alike(&short[s], &long[y]))
    };
    let mut after: usize = (by..HEIGHT).map(|y| differ(y, y - by)).sum();
    let (mut before, mut best) = (0, (after, 0));
    for at in 0..HEIGHT - by {
        before += differ(at, at);
        after -= differ(at + by, at);
        if before + after < best.0 {
            best = (before + after, at + 1);
        }
    }
    Some(Shift { at: best.1, by })
}

/// Changed blocks that touch, or nearly, as rectangles of blocks: left, top, right, bottom.
fn together(changed: &[bool]) -> Vec<[usize; 4]> {
    const NEAR: usize = 3;
    let mut seen = vec![false; changed.len()];
    let mut out = Vec::new();
    for start in 0..changed.len() {
        if !changed[start] || seen[start] {
            continue;
        }
        seen[start] = true;
        let mut todo = vec![start];
        let mut r = [COLS, ROWS, 0, 0];
        while let Some(at) = todo.pop() {
            let (x, y) = (at % COLS, at / COLS);
            r = [r[0].min(x), r[1].min(y), r[2].max(x + 1), r[3].max(y + 1)];
            for y in y.saturating_sub(NEAR)..(y + NEAR + 1).min(ROWS) {
                for x in x.saturating_sub(NEAR)..(x + NEAR + 1).min(COLS) {
                    let next = y * COLS + x;
                    if changed[next] && !seen[next] {
                        seen[next] = true;
                        todo.push(next);
                    }
                }
            }
        }
        out.push(r);
    }
    out.sort_by_key(|r| std::cmp::Reverse((r[2] - r[0]) * (r[3] - r[1])));
    out.truncate(MOST_AREAS);
    out
}

/// `long` against `short` pushed down by `s`. `long_is_after`: what was added is new, otherwise it went.
/// None: more of the page moves by itself than stands still.
fn against(
    short: &Picture,
    long: &Picture,
    s: Shift,
    moves: &[u8],
    long_is_after: bool,
) -> Option<Difference> {
    let mut changed = vec![false; COLS * ROWS];
    let (mut content, mut moving, mut n) = (0usize, 0usize, 0usize);
    for y in 0..ROWS {
        for x in 0..COLS {
            let l = block(long, x, y, &Some).expect("every row is there");
            // Parts of a page that moved land a pixel row higher or lower than the rest.
            let near = if s.by == 0 { &[1][..] } else { &[1, 0, 2] };
            let at = |by: usize| {
                block(short, x, y, &|y| {
                    Some((s.row(y)? + by).checked_sub(1)?.min(HEIGHT - 1))
                })
            };
            let fits = |b: &Block| !far(b.average, l.average);
            let b = near
                .iter()
                .find_map(|&by| at(by).filter(fits))
                .or_else(|| at(1));
            let differs = b.map_or(l.busy, |b| !fits(&b));
            if !(differs || l.busy || b.is_some_and(|b| b.busy)) {
                continue;
            }
            // `moves` was made of the pictures from before.
            let own = |y: usize| moves.get(y / BLOCK * COLS + x).is_some_and(|&m| m == 1);
            let mut at = y * BLOCK..(y + 1) * BLOCK;
            let by_itself = if long_is_after {
                at.any(|y| s.row(y).is_some_and(own))
            } else {
                own(at.start)
            };
            if by_itself {
                moving += 1;
                continue;
            }
            content += 1;
            if differs {
                changed[y * COLS + x] = true;
                let short_busy = b.is_some_and(|b| b.busy);
                let (was, is) = if long_is_after {
                    (short_busy, l.busy)
                } else {
                    (l.busy, short_busy)
                };
                n += if was && !is { GONE } else { 1 };
            }
        }
    }
    if moving > content {
        return None;
    }
    let areas = together(&changed).into_iter().map(|[l, t, r, b]| {
        let (top, end) = (t * BLOCK, b * BLOCK);
        // Where it is in the shorter picture. What isn't there is a line at its place.
        let place = |y: usize| s.row(y).unwrap_or(s.at.min(HEIGHT - BLOCK));
        let (up, low) = (place(top), place(end - 1) + 1);
        let (x, w) = (l * BLOCK, (r - l) * BLOCK);
        let on_long = [x, top, w, end - top];
        let on_short = [x, up, w, low.saturating_sub(up).max(BLOCK)];
        match long_is_after {
            true => Area {
                before: on_short,
                after: on_long,
            },
            false => Area {
                before: on_long,
                after: on_short,
            },
        }
    });
    Some(Difference {
        percent: (n as f64 * 100.0 / content.max(1) as f64).min(100.0),
        areas: areas.collect(),
    })
}

/// What changed. A page that grew or shrank is also compared with its lower part moved back
/// into place, and the better one counts: what was added or went is the change, not all under it.
pub fn compare(before: &Picture, after: &Picture, moves: &[u8]) -> Option<Difference> {
    let plain = against(before, after, Shift::NONE, moves, true)?;
    if Looks::of(plain.percent) == Looks::Same {
        return Some(plain);
    }
    let (b, a) = (rows(before), rows(after));
    let grew = shift(&b, &a).and_then(|s| against(before, after, s, moves, true));
    let shrank = shift(&a, &b).and_then(|s| against(after, before, s, moves, false));
    [Some(plain), grew, shrank]
        .into_iter()
        .flatten()
        .min_by(|a, b| a.percent.total_cmp(&b.percent))
}
