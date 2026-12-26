// SPDX-License-Identifier: GPL-3.0-or-later
//! The report as one web page, from the same [`Doc`]: it opens without a network, and
//! holds no script. For people who would rather not open a PDF.

use std::fmt::Write as _;

use base64::Engine as _;

use crate::colour;
use crate::doc::{Cell, Day, Doc, Part, Run, Section, Table};

fn esc(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&#39;"),
            c => out.push(c),
        }
    }
    out
}

fn rich(runs: &[Run]) -> String {
    runs.iter()
        .map(|r| {
            let mut t = esc(&r.t);
            if r.bold {
                t = format!("<b>{t}</b>");
            }
            if r.soft {
                t = format!("<span class=\"soft\">{t}</span>");
            }
            if ["https://", "http://", "mailto:"]
                .iter()
                .any(|p| r.href.starts_with(p))
            {
                t = format!("<a href=\"{}\" rel=\"noreferrer\">{t}</a>", esc(&r.href));
            }
            t
        })
        .collect()
}

const TICK: &str = r#"<svg class="ic" viewBox="0 0 16 16" aria-hidden="true"><path d="M3 8.5l3.2 3.2L13 4.8"/></svg>"#;
const WARN: &str = r#"<svg class="ic" viewBox="0 0 16 16" aria-hidden="true"><path d="M8 2.2 14.3 13.5H1.7zM8 6.8v2.9M8 11.6v.1"/></svg>"#;

fn strip(days: &[Day], sub: &str, down: &str, alt: &str) -> String {
    let w = 469.0 / days.len() as f64;
    let is_down = |i: usize| days.get(i) == Some(&Day::Down);
    let mut g = String::new();
    for (i, d) in days.iter().enumerate() {
        let at = format!(
            "x=\"{:.2}\" width=\"{:.2}\" rx=\"1.8\"",
            i as f64 * w + 1.0,
            w - 2.0
        );
        let _ = match d {
            Day::Up => write!(g, "<rect {at} height=\"34\" fill=\"var(--tint)\"/>"),
            Day::Down => write!(g, "<rect {at} height=\"34\" fill=\"#15181a\"/>"),
            Day::None => write!(
                g,
                "<rect {at} y=\"0.6\" height=\"32.8\" fill=\"none\" stroke=\"#7d868a\" stroke-width=\"0.8\" stroke-dasharray=\"2.4 2\"/>"
            ),
            Day::Later => Ok(()),
        };
        let near = is_down(i + 1) || (i > 0 && is_down(i - 1));
        let marked = [0, 7, 14, 21, days.len() - 1].contains(&i) && !near && *d != Day::Later;
        if is_down(i) || marked {
            let _ = write!(
                g,
                "<text x=\"{:.1}\" y=\"48\" text-anchor=\"middle\"{}>{}</text>",
                (i as f64 + 0.5) * w,
                if is_down(i) { " class=\"b\"" } else { "" },
                i + 1
            );
        }
    }
    let mut key = "<span><i class=\"up\"></i>Up at every check</span>".to_string();
    if days.contains(&Day::Down) {
        let _ = write!(key, "<span><i class=\"dn\"></i>{}</span>", esc(down));
    }
    if days.contains(&Day::None) {
        key += "<span><i class=\"no\"></i>Not measured</span>";
    }
    format!(
        "<figure><figcaption>Uptime by day <span>{}</span></figcaption><svg viewBox=\"0 0 469 52\" role=\"img\" aria-label=\"{}\">{g}</svg><div class=\"key\" aria-hidden=\"true\">{key}</div></figure>",
        esc(sub),
        esc(alt)
    )
}

fn line(part: &Part) -> String {
    let Part::Line {
        points,
        days,
        before,
        before_name,
        before_text,
        last_name,
        last_text,
        alt,
    } = part
    else {
        return String::new();
    };
    let Some(last) = points.last() else {
        return String::new();
    };
    let most = points
        .iter()
        .map(|p| p.1)
        .chain(*before)
        .fold(0.0, f64::max);
    let top = (((most + 0.05) * 2.0).ceil() / 2.0).max(1.5);
    let x = |d: u32| 24.0 + f64::from(d - 1) / f64::from(days - 1) * 353.0;
    let y = |v: f64| 6.0 + (1.0 - v / top) * 98.0;
    let every = match top {
        t if t > 20.0 => 10.0,
        t if t > 8.0 => 5.0,
        t if t > 4.0 => 2.0,
        t if t > 2.0 => 1.0,
        _ => 0.5,
    };
    let mut g = String::new();
    let mut v = 0.0;
    while v <= top + 0.001 {
        let _ = write!(
            g,
            "<path d=\"M24 {0:.1}H377\" stroke=\"{1}\" stroke-width=\"0.7\"/><text x=\"17\" y=\"{2:.1}\" text-anchor=\"end\">{3}</text>",
            y(v),
            if v == 0.0 { "#8b9397" } else { "#d9dddb" },
            y(v) + 3.4,
            if v == 0.0 {
                "0".into()
            } else {
                format!("{v:.1}")
            }
        );
        v += every;
    }
    for d in [1, 8, 15, 22, *days] {
        let _ = write!(
            g,
            "<text x=\"{:.1}\" y=\"119\" text-anchor=\"middle\">{d}</text>",
            x(d)
        );
    }
    let end = y(last.1);
    let label = |g: &mut String, y: f64, name: &str, value: &str| {
        let _ = write!(
            g,
            "<text x=\"386\" y=\"{:.1}\">{}</text><text class=\"b\" x=\"386\" y=\"{:.1}\">{}</text>",
            y - 1.0,
            esc(name),
            y + 10.0,
            esc(value)
        );
    };
    if let Some(b) = before {
        let yp = y(*b);
        let _ = write!(
            g,
            "<path d=\"M24 {yp:.1}H377\" stroke=\"#15181a\" stroke-width=\"0.9\" stroke-dasharray=\"3 3\"/>"
        );
        let t = if (yp - end).abs() < 28.0 {
            end + if yp <= end { -28.0 } else { 28.0 }
        } else {
            yp
        };
        label(&mut g, t, before_name, before_text);
    }
    // A day nobody measured breaks the line.
    let mut path = String::new();
    let mut was = 0;
    for (d, v) in points {
        let go = if was > 0 && *d == was + 1 { 'L' } else { 'M' };
        // A point of its own still shows, as a dot.
        let _ = write!(path, "{go}{0:.1} {1:.1}h0", x(*d), y(*v));
        was = *d;
    }
    let _ = write!(
        g,
        "<path d=\"{path}\" fill=\"none\" stroke=\"var(--at)\" stroke-width=\"2\" stroke-linejoin=\"round\" stroke-linecap=\"round\"/><circle cx=\"{:.1}\" cy=\"{end:.1}\" r=\"3.4\" fill=\"var(--at)\" stroke=\"#fff\" stroke-width=\"1.4\"/>",
        x(last.0)
    );
    label(&mut g, end, last_name, last_text);
    format!(
        "<figure><figcaption>Time for the home page to answer <span>seconds, average of each day</span></figcaption><svg viewBox=\"0 0 469 123\" role=\"img\" aria-label=\"{}\">{g}</svg></figure>",
        esc(alt)
    )
}

fn part(p: &Part, h: &str) -> String {
    match p {
        Part::Lead { lines } => lines
            .iter()
            .map(|l| format!("<p class=\"lead\">{}</p>", rich(l)))
            .collect(),
        Part::Say { runs } => format!("<p>{}</p>", rich(runs)),
        Part::Words { runs } => format!("<p class=\"words\">{}</p>", rich(runs)),
        Part::Strip {
            days,
            sub,
            down,
            alt,
        } => strip(days, sub, down, alt),
        Part::Line { .. } => line(p),
        Part::Problem {
            title,
            plain,
            open,
            state,
        } => {
            let mut s = format!("<{h}>{}</{h}>", esc(title));
            if !plain.is_empty() {
                let _ = write!(s, "<p class=\"soft\">{}</p>", esc(plain));
            }
            if !state.is_empty() {
                let mark = match open {
                    Some(true) => WARN,
                    Some(false) => TICK,
                    None => "",
                };
                let _ = write!(s, "<p>{mark}{}</p>", rich(state));
            }
            let class = if *open == Some(true) { " open" } else { "" };
            format!("<div class=\"prob{class}\">{s}</div>")
        }
        Part::Note { text } => format!("<p>{}</p>", esc(text)),
        Part::Next { title, why } => format!(
            "<div class=\"prob\"><{h}>{}</{h}><p class=\"soft\">{}</p></div>",
            esc(title),
            esc(why)
        ),
        Part::Method { what, how } => {
            format!("<dl><dt>{}</dt><dd>{}</dd></dl>", esc(what), esc(how))
        }
        Part::Made => "<p class=\"words\">Made with WP Sites HQ</p>".into(),
    }
}

fn table(t: &Table, total: bool) -> String {
    // The columns set to the right, as in the PDF.
    let right: &[usize] = match t.kind.as_str() {
        "updates" => &[2, 3],
        "outages" => &[2],
        "compare" => &[1, 2, 3],
        "searches" => &[1, 2],
        "glance" => &[1, 2, 4],
        _ => &[],
    };
    let class = |i: usize| {
        // Numbers and dates are never cut in two: "£8,428.0" over "0" is another amount.
        if right.contains(&i) {
            " class=\"r\""
        } else if i == 0 && matches!(t.kind.as_str(), "outages" | "posts") {
            " class=\"n\""
        } else {
            ""
        }
    };
    let mut s = "<div class=\"wide\"><table><thead><tr>".to_string();
    for (i, h) in t.head.iter().enumerate() {
        let _ = write!(s, "<th scope=\"col\"{}>{}</th>", class(i), esc(h));
    }
    s += "</tr></thead><tbody>";
    for (n, row) in t.rows.iter().enumerate() {
        s += if total && n + 1 == t.rows.len() {
            "<tr class=\"total\">"
        } else {
            "<tr>"
        };
        for (i, c) in row.iter().enumerate() {
            let body = match c {
                Cell::Empty => String::new(),
                Cell::Version { from, to } => format!(
                    "<span class=\"soft\">{}</span> <span aria-label=\"to\">→</span> {}",
                    esc(from),
                    esc(to)
                ),
                Cell::Text { runs, small, mark } => {
                    let mark = match mark.as_str() {
                        "open" => WARN,
                        "fixed" => TICK,
                        _ => "",
                    };
                    let small = if small.is_empty() {
                        String::new()
                    } else {
                        format!("<small>{}</small>", esc(small))
                    };
                    format!("{mark}{}{small}", rich(runs))
                }
            };
            let _ = write!(s, "<td{}>{body}</td>", class(i));
        }
        s += "</tr>";
    }
    s + "</tbody></table></div>"
}

fn section(s: &Section, level: u8) -> String {
    let inner = format!("h{}", level + 1);
    let mut body: String = s.groups.iter().flatten().map(|p| part(p, &inner)).collect();
    if let Some(t) = &s.table {
        body += &table(t, false);
    }
    format!(
        "<section><h{level}>{}</h{level}><div>{body}</div></section>\n",
        esc(&s.title)
    )
}

const CSS: &str = "*{box-sizing:border-box}body{margin:0;font:400 16px/1.55 Figtree,system-ui,sans-serif;color:#15181a;background:#fff;font-variant-numeric:tabular-nums;overflow-wrap:anywhere}\
main{max-width:800px;margin:0 auto;padding:40px 24px 56px}.band{height:20px;background:var(--a)}.band.pale{border-bottom:1px solid #b9bfbc}\
b{font-weight:600}a{color:var(--at)}.soft,.words,small,figcaption span,.key,dd,th{color:#545c60}\
header{display:flex;justify-content:space-between;align-items:center;gap:24px;min-height:44px}header img{height:44px;max-width:300px;object-fit:contain;object-position:left}\
.agency{font:600 20px/1.2 Outfit,Figtree,sans-serif}h1{font:600 clamp(28px,6vw,52px)/1.12 Outfit,Figtree,sans-serif;letter-spacing:-.02em;margin:44px 0 0}\
.month{font:300 clamp(28px,6vw,52px)/1.12 Outfit,Figtree,sans-serif;letter-spacing:-.02em;color:var(--at);margin:0 0 16px}\
section,.fig{display:grid;grid-template-columns:150px minmax(0,1fr);gap:8px 24px;border-top:1px solid #d9dddb;padding:16px 0 28px}\
section>h2,section>h3{font-size:15px;line-height:1.5;margin:0}section>div>:first-child{margin-top:0}p{margin:0 0 8px}.lead{font-size:18px;line-height:1.5}.words,.key,small,dl,figcaption{font-size:14px}\
.fig{padding:10px 0;align-items:baseline}.fig dt{font-weight:600;width:auto}.fig b{font:600 26px/1.15 Outfit,Figtree,sans-serif}.fig dd{margin:0;display:grid;grid-template-columns:220px 1fr;gap:16px;align-items:baseline;color:#15181a}\
.site{border-top:2px solid #15181a;margin-top:40px;padding:24px 0}.site h2{font:600 32px/1.15 Outfit,Figtree,sans-serif;letter-spacing:-.02em;margin:0 0 4px}\
figure{margin:18px 0 12px}figcaption{font-weight:600;margin-bottom:8px}figcaption span{font-weight:400}svg{display:block;width:100%;height:auto}svg text{font-size:10.5px;fill:#545c60}svg .b{font-weight:600;fill:#15181a}\
.ic{display:inline-block;width:14px;height:14px;margin-right:6px;vertical-align:-2px;fill:none;stroke:#15181a;stroke-width:2;stroke-linecap:round;stroke-linejoin:round}\
.key{display:flex;flex-wrap:wrap;gap:4px 18px;margin-top:8px}.key i{display:inline-block;width:10px;height:14px;border-radius:2px;margin-right:6px;vertical-align:-2px}.up{background:var(--tint)}.dn{background:#15181a}.no{border:1px dashed #7d868a}\
.prob{margin:12px 0}.prob :is(h3,h4){font-size:16px;margin:0}.prob p{margin:0 0 4px}.prob.open{border:1.5px solid #15181a;border-radius:4px;padding:14px 16px}\
.wide{overflow-x:auto}table{width:100%;overflow-wrap:break-word;border-collapse:collapse;font-size:15px;margin-top:8px}th{font-weight:400;font-size:14px;text-align:left}td,th{padding:7px 16px 7px 0;vertical-align:top}td{border-top:1px solid #d9dddb}td:last-child,th:last-child{padding-right:0}.r{text-align:right}.r,.n{white-space:nowrap}td small{display:block}.total td{border-top:1.5px solid #15181a}\
dl{display:grid;grid-template-columns:120px 1fr;gap:16px;margin:0 0 6px}dt{font-weight:600}dd{margin:0}footer{border-top:1px solid #d9dddb;padding-top:12px;font-size:14px;color:#545c60}\
@media (max-width:640px){section,.fig{grid-template-columns:minmax(0,1fr)}.fig dd{grid-template-columns:1fr 1fr}td,th{padding-right:10px}dl{grid-template-columns:1fr;gap:0}}\
@media print{section,figure,.prob,tr{break-inside:avoid}main{padding:0}}";

/// The whole report as one file.
pub fn html(d: &Doc) -> String {
    let b64 = |b: &[u8]| base64::engine::general_purpose::STANDARD.encode(b);
    let accent = colour::accent(&d.brand.accent);
    let mut h = format!(
        "<!doctype html>\n<html lang=\"en\"><head><meta charset=\"utf-8\"><meta name=\"viewport\" content=\"width=device-width\"><meta http-equiv=\"Content-Security-Policy\" content=\"default-src 'none'; style-src 'unsafe-inline'; img-src data:; font-src data:\"><title>{}</title><style>",
        esc(&d.title)
    );
    for (family, weight, font) in [
        ("Figtree", 400, crate::engine::FONTS[0]),
        ("Figtree", 600, crate::engine::FONTS[2]),
        ("Outfit", 300, crate::engine::FONTS[4]),
        ("Outfit", 600, crate::engine::FONTS[5]),
    ] {
        let _ = write!(
            h,
            "@font-face{{font-family:{family};font-weight:{weight};src:url(data:font/ttf;base64,{})}}",
            b64(font)
        );
    }
    let _ = write!(
        h,
        ":root{{--a:{accent};--at:{};--tint:{}}}{CSS}</style></head><body><div class=\"band{}\"></div><main><header>",
        colour::words(&accent),
        colour::tint(&accent),
        if colour::pale(&accent) { " pale" } else { "" }
    );
    match &d.brand.logo {
        Some(l) => {
            let kind = match l.ext.as_str() {
                "svg" => "svg+xml",
                "jpg" => "jpeg",
                _ => "png",
            };
            let _ = write!(
                h,
                "<img src=\"data:image/{kind};base64,{}\" alt=\"{}\">",
                esc(&l.data),
                esc(&d.brand.name)
            );
        }
        None => {
            let _ = write!(h, "<span class=\"agency\">{}</span>", esc(&d.brand.name));
        }
    }
    let _ = writeln!(
        h,
        "<span class=\"soft\">Website report</span></header><h1>{}</h1><p class=\"month\">{}</p><p class=\"soft\">{}</p>",
        esc(&d.client),
        esc(&d.month),
        esc(&d.covers.replace(", listed on the next page", ""))
    );
    h += &section(&d.summary, 2);
    for f in &d.figures {
        let value: String = f
            .value
            .iter()
            .map(|v| {
                if v.big {
                    format!("<b>{}</b>", esc(&v.t))
                } else {
                    esc(&v.t)
                }
            })
            .collect();
        let _ = writeln!(
            h,
            "<dl class=\"fig\"><dt>{}</dt><dd><span>{value}</span><span class=\"soft\">{}</span></dd></dl>",
            esc(&f.name),
            esc(&f.before)
        );
    }
    if let Some(n) = &d.note {
        h += &section(n, 2);
    }
    if let Some(g) = &d.glance {
        let t = Table {
            kind: "glance".into(),
            head: g.head.clone(),
            rows: g.rows.clone(),
        };
        let _ = writeln!(
            h,
            "<div class=\"site\"><h2>All sites at a glance</h2><p>{}</p>{}</div>",
            rich(&g.say),
            table(&t, true)
        );
    }
    for s in &d.sites {
        let _ = writeln!(
            h,
            "<div class=\"site\"><h2>{}</h2><p class=\"soft\">{}</p></div>",
            esc(&s.name),
            rich(&s.address)
        );
        for x in &s.sections {
            h += &section(x, 3);
        }
    }
    for s in &d.back {
        h += &section(s, 2);
    }
    let _ = writeln!(h, "<footer>{}</footer></main></body></html>", esc(&d.foot));
    h
}
