// SPDX-License-Identifier: GPL-3.0-or-later
//! About how long a backup takes, before it runs and while it does.
//!
//! An answer of a site costs its own time however little is in it: WordPress starts for each. Then some more for each
//! file, which is opened, read, hashed and packed by itself, and for each byte. One of the three alone says little: a
//! site with 60,000 small files takes hours over a line that would bring its bytes in minutes.

/// Seconds for an answer with nothing in it, for one more file in it, and for one more byte.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub(super) struct Cost {
    pub answer: f64,
    pub file: f64,
    pub byte: f64,
}

/// One answer: how long it took, and what was in it.
#[derive(Debug, Clone, Copy, Default)]
pub(super) struct Took {
    pub seconds: f64,
    pub files: f64,
    pub bytes: f64,
}

impl Cost {
    /// From an answer with next to nothing in it, one with many small files and one with few large ones.
    pub fn of(least: Took, small: Took, large: Took) -> Self {
        // The first may have been unlucky: no answer costs more than the quickest of the three.
        let answer = least.seconds.min(small.seconds).min(large.seconds);
        let (s, l) = (small.seconds - answer, large.seconds - answer);
        // Two answers, two unknowns.
        let both = small.files * large.bytes - large.files * small.bytes;
        let (mut file, mut byte) = match both.abs() > 1e-6 * small.files * large.bytes {
            true => (
                (s * large.bytes - l * small.bytes) / both,
                (l * small.files - s * large.files) / both,
            ),
            false => (-1.0, 0.0),
        };
        // Chance, or two answers much alike: all of it goes to one of the two.
        if file < 0.0 {
            (file, byte) = (0.0, (s + l) / (small.bytes + large.bytes).max(1.0));
        } else if byte < 0.0 {
            (file, byte) = ((s + l) / (small.files + large.files).max(1.0), 0.0);
        }
        Self { answer, file, byte }
    }

    pub fn seconds(&self, answers: f64, files: f64, bytes: f64) -> f64 {
        answers * self.answer + files * self.file + bytes * self.byte
    }
}

/// What a backup does, as far as it takes time.
#[derive(Debug, Clone, Copy, Default)]
pub(super) struct Work {
    /// Requests for files, as the backup will make them.
    pub answers: f64,
    pub files: f64,
    pub bytes: f64,
    pub rows: f64,
    /// Requests for rows.
    pub row_answers: f64,
    /// Seconds to list all files. It is done twice, once of them already.
    pub listing: f64,
    /// Seconds after which the site ends an answer, full or not.
    pub limit: f64,
}

/// Bytes a second that this computer packs, seals and writes, and later reads back.
// shortcut: not measured, upgrade when backups over a fast line are guessed too short.
const HERE: f64 = 40e6;

/// The fewest and the most seconds it may take. `row`: seconds a byte of rows took. `sure`: every answer came at once.
pub(super) fn range(work: &Work, cost: &Cost, row: f64, sure: bool) -> (u64, u64) {
    let reading = cost.seconds(0.0, work.files, work.bytes);
    // What doesn't fit into the site's time is asked for again.
    let more = reading / work.limit.max(1.0);
    let all = (work.answers + more + work.row_answers) * cost.answer
        + reading
        + work.rows * row
        + work.listing
        + (work.bytes + work.rows) / HERE;
    // A site is quicker at night, and files differ: three answers don't tell more than this.
    let off = if sure { 1.6 } else { 2.5 };
    ((all / off) as u64, (all * off).ceil() as u64 + 5)
}

/// Files that go into one request at the most, and the bytes: what a pace is measured in.
const FILES: f64 = 500.0;
const BYTES: f64 = 4.0 * 1024.0 * 1024.0;

/// How fast answers come while it runs. Older ones count less.
#[derive(Debug, Clone, Default)]
pub(super) struct Pace {
    files: f64,
    both: f64,
    bytes: f64,
    by_files: f64,
    by_bytes: f64,
    /// All seconds, and all of what they brought, in those units.
    seconds: f64,
    units: f64,
    answers: u32,
}

impl Pace {
    pub fn add(&mut self, t: Took) {
        let (f, b) = (t.files / FILES, t.bytes / BYTES);
        for x in [
            &mut self.files,
            &mut self.both,
            &mut self.bytes,
            &mut self.by_files,
            &mut self.by_bytes,
            &mut self.seconds,
            &mut self.units,
        ] {
            *x *= 0.97;
        }
        self.files += f * f;
        self.both += f * b;
        self.bytes += b * b;
        self.by_files += f * t.seconds;
        self.by_bytes += b * t.seconds;
        self.seconds += t.seconds;
        self.units += f + b;
        self.answers += 1;
    }

    /// Enough of it to go by.
    fn known(&self, least: u32) -> bool {
        self.answers >= least && self.units > 0.0
    }

    /// Seconds for 500 files, and for 4 MB.
    fn rates(&self) -> (f64, f64) {
        // Until files and bytes can be told apart, both cost the same.
        let same = self.seconds / self.units.max(1e-9);
        let hold = 0.3;
        let (a, d, c) = (self.files + hold, self.bytes + hold, self.both);
        let (x, y) = (self.by_files + hold * same, self.by_bytes + hold * same);
        let all = a * d - c * c;
        let (f, b) = ((x * d - y * c) / all, (y * a - x * c) / all);
        match (f < 0.0, b < 0.0) {
            (true, _) => (0.0, y / d),
            (_, true) => (x / a, 0.0),
            _ => (f, b),
        }
    }

    pub fn left(&self, files: f64, bytes: f64) -> f64 {
        let (f, b) = self.rates();
        files / FILES * f + bytes / BYTES * b
    }
}

/// What is still to do, for the time that is left.
#[derive(Debug, Clone, Copy, Default)]
pub(super) struct Still {
    pub files: f64,
    pub bytes: f64,
    pub tables: f64,
    pub rows: f64,
    /// Bytes that are read back at the end.
    pub back: f64,
}

/// How long a run still takes, from what it did.
#[derive(Debug, Default)]
pub(super) struct Left {
    pub files: Pace,
    pub rows: Pace,
    /// Seconds one listing took.
    pub listing: f64,
    /// Seconds of work since this began to count, and what it says now.
    worked: f64,
    says: Option<f64>,
}

/// So many answers and seconds before anything is said.
const ANSWERS: u32 = 8;
const SECONDS: f64 = if cfg!(test) { 0.0 } else { 45.0 };

impl Left {
    /// It was offline: what was before says nothing about what comes, and the time didn't go on.
    pub fn anew(&mut self) {
        let listing = self.listing;
        *self = Self {
            listing,
            ..Self::default()
        };
    }

    /// `took`: the seconds since the last time. `None`: not known yet.
    pub fn after(&mut self, took: f64, s: &Still) -> Option<u64> {
        self.worked += took;
        let is_rows = s.files == 0.0;
        let enough = self.files.known(ANSWERS) || (is_rows && self.rows.known(ANSWERS));
        if self.worked < SECONDS || !enough {
            return None;
        }
        // Rows cost about what the bytes of files do, until some were read.
        let rows = match self.rows.known(3) {
            true => &self.rows,
            false => &self.files,
        };
        let now = self.files.left(s.files, s.bytes)
            + rows.left(s.tables, s.rows)
            + self.listing
            + s.back / HERE;
        // It follows slowly, more so when much is left: one slow answer isn't a slow site.
        let says = self.says.map_or(now, |was| {
            let was = (was - took).max(0.0);
            was + (now - was) * (1.0 - (-took / (45.0 + now / 20.0)).exp())
        });
        self.says = Some(says);
        Some(says as u64)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A site as it is: what an answer with so many files and bytes takes, and how many answers all of it needs.
    struct Site {
        cost: Cost,
        limit: f64,
        files: Vec<f64>,
        rows: f64,
    }

    impl Site {
        /// The requests as the backup makes them.
        fn requests(&self) -> Vec<(f64, f64)> {
            let mut out = vec![];
            let (mut n, mut bytes) = (0.0, 0.0);
            for size in &self.files {
                let mut size = *size;
                if n > 0.0 && (n >= FILES || bytes + size > BYTES) {
                    out.push((n, bytes));
                    (n, bytes) = (0.0, 0.0);
                }
                while size > BYTES {
                    out.push((1.0, BYTES));
                    size -= BYTES;
                }
                (n, bytes) = (n + 1.0, bytes + size);
            }
            out.push((n, bytes));
            // What doesn't fit into its time comes in the next.
            let split = |(n, bytes): (f64, f64)| {
                let work = n * self.cost.file + bytes * self.cost.byte;
                let parts = (work / self.limit).ceil().max(1.0);
                vec![(n / parts, bytes / parts); parts as usize]
            };
            out.into_iter().flat_map(split).collect()
        }

        fn took(&self, (files, bytes): (f64, f64)) -> Took {
            Took {
                seconds: self.cost.seconds(1.0, files, bytes),
                files,
                bytes,
            }
        }

        /// Seconds it really takes, and what is guessed before it.
        fn both(&self) -> (f64, (u64, u64)) {
            let all = self.requests();
            let bytes: f64 = self.files.iter().sum();
            let files = self.files.len() as f64;
            let listing = (files / 2000.0).ceil() * self.cost.answer;
            let row_answers = (self.rows / BYTES).ceil() + 1.0;
            let reading: f64 = all.iter().map(|r| self.took(*r).seconds).sum();
            let real = reading
                + row_answers * self.cost.answer
                + self.rows * self.cost.byte
                + 2.0 * listing
                + (bytes + self.rows) / HERE;
            let most = |by: fn(&(f64, f64)) -> f64| {
                *all.iter().max_by(|a, b| by(a).total_cmp(&by(b))).unwrap()
            };
            let cost = Cost::of(
                self.took((1.0, 10.0)),
                self.took(most(|r| r.0)),
                self.took(most(|r| r.1 / r.0)),
            );
            let work = Work {
                // As many as there are before the site's time limit splits any.
                answers: Site {
                    limit: f64::INFINITY,
                    files: self.files.clone(),
                    ..*self
                }
                .requests()
                .len() as f64,
                files,
                bytes,
                rows: self.rows,
                row_answers,
                listing,
                limit: self.limit,
            };
            (real, range(&work, &cost, cost.byte, true))
        }
    }

    /// Sizes as of a WordPress: most files are small, a few pictures and films hold the bytes.
    fn sizes(files: usize, bytes: f64) -> Vec<f64> {
        let mut out: Vec<f64> = (0..files)
            .map(|i| match i * 7919 % 100 {
                0..70 => 3_000.0,
                70..95 => 30_000.0,
                95..99 => 200_000.0,
                _ => 900_000.0,
            })
            .collect();
        let all: f64 = out.iter().sum();
        out.iter_mut().for_each(|s| *s *= bytes / all);
        out
    }

    #[test]
    fn a_real_site_that_took_two_hours_is_in_the_range() {
        // 62,626 files, 135 tables, 2 GB, 4 s an answer; it took 2 h 7 min. The time for a file is reckoned back from that.
        let site = Site {
            cost: Cost {
                answer: 4.0,
                file: 0.07,
                byte: 0.35e-6,
            },
            limit: 15.0,
            files: sizes(62_626, 1.9e9),
            rows: 0.1e9,
        };
        let (real, (least, most)) = site.both();
        assert!((7000.0..8200.0).contains(&real), "{real}");
        assert!(least < 7620 && 7620 < most, "{least} to {most}");
        assert!(most / least < 3, "{least} to {most} says nothing");
        // The bytes alone, as it was guessed before, said 50 minutes.
        assert!(least > 3000);
    }

    #[test]
    fn many_small_files_on_a_slow_site_and_a_few_large_ones_on_a_fast_one() {
        let cost = |answer, file, byte| Cost { answer, file, byte };
        for (cost, files) in [
            (cost(3.0, 0.03, 1e-6), vec![2_000.0; 40_000]),
            (cost(0.1, 0.0005, 0.02e-6), vec![700e6; 6]),
            (cost(0.3, 0.001, 0.5e-6), sizes(9_000, 600e6)),
        ] {
            let site = Site {
                cost,
                limit: 15.0,
                files,
                rows: 20e6,
            };
            let (real, (least, most)) = site.both();
            assert!(
                least as f64 <= real && real <= most as f64,
                "{real} isn't {least} to {most}"
            );
        }
    }

    #[test]
    fn answers_that_differ_by_chance_give_no_time_below_nothing() {
        let t = |seconds, files, bytes| Took {
            seconds,
            files,
            bytes,
        };
        for (a, b, c) in [
            (t(5.0, 1.0, 9.0), t(1.0, 500.0, 1e5), t(2.0, 1.0, 4e6)),
            (t(1.0, 1.0, 9.0), t(9.0, 500.0, 1e5), t(1.0, 1.0, 4e6)),
            (t(1.0, 1.0, 9.0), t(1.2, 3.0, 1e4), t(1.1, 3.0, 1e4)),
            (t(1.0, 1.0, 0.0), t(1.0, 1.0, 0.0), t(1.0, 1.0, 0.0)),
        ] {
            let c = Cost::of(a, b, c);
            assert!(c.answer >= 0.0 && c.file >= 0.0 && c.byte >= 0.0, "{c:?}");
            assert!(c.seconds(1.0, 500.0, 4e6).is_finite());
        }
    }

    /// Runs a site through and gives what was said after each answer: seconds really left, seconds said.
    fn run(answers: &[(f64, f64)], cost: Cost) -> Vec<(f64, Option<u64>)> {
        let mut left = Left::default();
        let (files, bytes): (f64, f64) = answers
            .iter()
            .fold((0.0, 0.0), |s, a| (s.0 + a.0, s.1 + a.1));
        let mut still = Still {
            files,
            bytes,
            ..Default::default()
        };
        let mut real: f64 = answers.iter().map(|a| cost.seconds(1.0, a.0, a.1)).sum();
        let mut out = vec![];
        for (i, (f, b)) in answers.iter().enumerate() {
            // Every answer takes a bit more or less.
            let chance = 1.0 + 0.4 * ((i * 37 % 11) as f64 / 10.0 - 0.5);
            let seconds = cost.seconds(1.0, *f, *b);
            left.files.add(Took {
                seconds: seconds * chance,
                files: *f,
                bytes: *b,
            });
            still.files -= f;
            still.bytes = (still.bytes - b).max(0.0);
            real -= seconds;
            out.push((real, left.after(seconds * chance, &still)));
        }
        out
    }

    #[test]
    fn while_it_runs_files_count_as_much_as_bytes() {
        let cost = Cost {
            answer: 4.0,
            file: 0.02,
            byte: 0.5e-6,
        };
        // Films first, then the small files that take most of the time.
        let mut answers = vec![(1.0, BYTES); 60];
        answers.extend(vec![(500.0, 1e6); 200]);
        let said = run(&answers, cost);
        assert!(said[..7].iter().all(|s| s.1.is_none()), "too early to tell");
        // By the bytes alone 80 % would be done by now, with 95 % of the time still to go.
        for (real, said) in &said[90..240] {
            let said = said.expect("known by now") as f64;
            assert!(
                (0.7..1.4).contains(&(said / real)),
                "{said} instead of {real}"
            );
        }
        // It never jumps: from one answer to the next by a few percent.
        for w in said[70..].windows(2) {
            let (a, b) = (w[0].1.unwrap() as f64, w[1].1.unwrap() as f64);
            assert!((a - b).abs() < 30.0 + a * 0.08, "{a} then {b}");
        }
    }

    #[test]
    fn after_a_pause_it_begins_anew() {
        let mut left = Left::default();
        let t = Took {
            seconds: 10.0,
            files: 500.0,
            bytes: 1e6,
        };
        let still = Still {
            files: 5000.0,
            bytes: 1e7,
            ..Default::default()
        };
        let after = |left: &mut Left| {
            left.files.add(t);
            left.after(10.0, &still)
        };
        assert!((0..20).filter_map(|_| after(&mut left)).last().is_some());
        left.anew();
        assert_eq!(after(&mut left), None);
    }
}
