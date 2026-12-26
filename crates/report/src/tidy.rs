// SPDX-License-Identifier: GPL-3.0-or-later
//! Names and titles come from sites and people. None of it can steer the text around
//! it, run off the page or hide a character.

use crate::facts::{Branding, Choices, Facts, Read};

/// The longest a name or title gets. Nobody writes longer ones by hand.
const LONGEST: usize = 300;
/// A word this long gets places to break.
const WORD: usize = 32;

/// Signs that turn or steer text, or are never seen.
fn hidden(c: char) -> bool {
    matches!(c,
        '\u{ad}' | '\u{61c}' | '\u{180e}' | '\u{200b}' | '\u{200e}' | '\u{200f}'
        | '\u{202a}'..='\u{202e}' | '\u{2060}'..='\u{206f}' | '\u{feff}' | '\u{fff9}'..='\u{fffc}'
        | '\u{e0000}'..='\u{e001f}')
}

/// Hebrew, Arabic and their kin.
fn leftward(c: char) -> bool {
    matches!(c as u32, 0x0590..=0x08ff | 0xfb1d..=0xfdff | 0xfe70..=0xfefc | 0x10800..=0x10fff | 0x1e800..=0x1efff)
}

/// One line of plain text, safe beside other text.
pub(crate) fn line(s: &str) -> String {
    cut(s, LONGEST, WORD)
}

fn cut(s: &str, longest: usize, word: usize) -> String {
    let mut out = String::new();
    let (mut n, mut run, mut space) = (0usize, 0, true);
    for c in s.chars() {
        if c.is_whitespace() && c != '\u{a0}' || c.is_control() {
            if !space {
                out.push(' ');
                (space, run) = (true, 0);
            }
            continue;
        }
        if hidden(c) {
            continue;
        }
        if n == longest {
            out.push('…');
            break;
        }
        // Never before a mark that belongs to the letter before it.
        if run >= word && c.is_alphanumeric() {
            out.push('\u{200b}');
            run = 0;
        }
        out.push(c);
        (n, run, space) = (n + 1, run + 1, false);
    }
    let out = out.trim_end().to_string();
    if out.chars().any(leftward) {
        // Its own direction stays its own: the words around it keep their order.
        format!("\u{2068}{out}\u{2069}")
    } else {
        out
    }
}

fn paragraphs(s: &str) -> String {
    s.lines()
        .map(|l| cut(l, usize::MAX, WORD))
        .filter(|l| !l.is_empty())
        .collect::<Vec<_>>()
        .join("\n")
}

pub(crate) fn all(f: &Facts, c: &Choices, b: &Branding) -> (Facts, Choices, Branding) {
    let (mut f, mut c, mut b) = (f.clone(), c.clone(), b.clone());
    let fix = |s: &mut String| *s = line(s);
    let fix_some = |s: &mut Option<String>| {
        *s = s.as_deref().map(line).filter(|s| !s.is_empty());
    };
    fix(&mut f.client);
    fix(&mut f.zone);
    for s in &mut f.sites {
        fix(&mut s.name);
        // It is a link too: `words` breaks up what is shown of it.
        s.url = cut(&s.url, 2000, usize::MAX);
        if s.name.is_empty() {
            s.name = s.url.clone();
        }
        fix_some(&mut s.wordpress);
        fix_some(&mut s.php);
        for o in &mut s.outages {
            fix(&mut o.why);
        }
        for u in &mut s.updates {
            fix(&mut u.name);
            fix_some(&mut u.from);
            fix_some(&mut u.to);
        }
        for x in [&mut s.security, &mut s.security_before] {
            x.changed.iter_mut().for_each(fix);
            for p in &mut x.problems {
                fix(&mut p.name);
                fix(&mut p.title);
                fix(&mut p.installed);
                fix_some(&mut p.fixed_in);
                fix_some(&mut p.gone_to);
                if let Some(o) = &mut p.offer {
                    fix_some(&mut o.version);
                }
            }
        }
        if let Read::Got(p) = &mut s.posts {
            p.list.iter_mut().for_each(|p| fix(&mut p.title));
        }
        if let Read::Got(x) = &mut s.store {
            fix(&mut x.now.currency);
        }
        if let Read::Got(x) = &mut s.search {
            x.top.iter_mut().for_each(|q| fix(&mut q.words));
        }
    }
    c.note = paragraphs(&c.note);
    for n in &mut c.next {
        fix(&mut n.title);
        // A paragraph of its own words: as long as they like.
        n.why = paragraphs(&n.why).replace('\n', " ");
    }
    fix(&mut b.name);
    fix(&mut b.contact);
    (f, c, b)
}

#[cfg(test)]
mod tests {
    use super::line;

    #[test]
    fn a_title_is_one_plain_line_that_can_break() {
        assert_eq!(line("  A\u{0}\u{7}b\r\n\tc \u{1b}[31m"), "A b c [31m");
        assert_eq!(line("evil\u{202e}gpj.exe"), "evilgpj.exe");
        assert_eq!(
            line("#let x = <b>&amp;</b> \\n"),
            "#let x = <b>&amp;</b> \\n"
        );
        assert_eq!(line("مخبز"), "\u{2068}مخبز\u{2069}");
        let long = line(&"x".repeat(1000));
        assert!(long.ends_with('…') && long.contains('\u{200b}'));
        assert_eq!(line("श्री अन्नपूर्णा"), "श्री अन्नपूर्णा");
        assert_eq!(
            line("👨\u{200d}🍳"),
            "👨\u{200d}🍳",
            "a joined emoji stays one"
        );
    }
}
