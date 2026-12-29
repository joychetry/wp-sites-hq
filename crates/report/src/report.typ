// SPDX-License-Identifier: GPL-3.0-or-later
// The client report. Every word arrives in data.json as a string, and a string is
// only ever text here: nothing a site or a person wrote is read as markup or code.
#let d = json("/data.json")

#let ink = rgb("#15181a")
#let soft = rgb("#545c60")
#let hair = rgb("#d9dddb")
#let accent = rgb(d.brand.accent)
#let words = rgb(d.brand.words)
#let tint = rgb(d.brand.tint)
#let (pw, ph) = if d.letter { (215.9mm, 279.4mm) } else { (210mm, 297mm) }
#let full = pw - 40mm
#let side-w = 40mm
#let main-w = full - side-w - 6mm
#let sans = ("Figtree", ..d.fallback)
#let display = ("Outfit", ..d.fallback)
#let u = 0.75pt // the design's charts are drawn in these

#set document(title: d.title, author: d.brand.name)
#set page(width: pw, height: ph)
#set text(font: sans, size: 10pt, fill: ink, lang: "en", number-width: "tabular", hyphenate: false)
#set par(leading: 0pt, spacing: 0pt, justify: false, linebreaks: "optimized")
#set block(spacing: 0pt)
#set stack(spacing: 0pt)
#show heading: it => it.body
#show title: it => it.body
#show figure: it => align(left, it.body)
#set table(stroke: none, inset: 0pt)

// Text with an exact line height, so the page breaks fall where the design's do.
#let set-in(size, high, body, face: sans, ..more) = {
  let (up, down) = if face == display { (1.0, 0.26) } else { (0.95, 0.25) }
  let half = (high - up - down) / 2
  text(font: face, size: size, top-edge: (up + half) * 1em, bottom-edge: -(down + half) * 1em, ..more, body)
}
#let p(size, high, body, ..more) = par(set-in(size, high, body, ..more))
#let run(r) = {
  let body = if r.bold { text(weight: 700, r.t) } else { r.t }
  if r.accent { body = text(fill: words, body) }
  if r.soft { body = text(fill: soft, body) }
  if r.href != "" { link(r.href, body) } else { body }
}
#let rich(runs) = runs.map(run).join()

#let icon(size, thick, paint, ..parts) = pdf.artifact(box(width: size, height: size, place(top + left, curve(
  stroke: (paint: paint, thickness: thick, cap: "round", join: "round"), ..parts))))
#let tick(size, paint) = {
  let k = size / 16
  icon(size, 2 * k, paint, curve.move((3 * k, 8.5 * k)), curve.line((6.2 * k, 11.7 * k)), curve.line((13 * k, 4.8 * k)))
}
#let warn(size, paint) = {
  let k = size / 16
  icon(size, 2 * k, paint, curve.move((8 * k, 2.2 * k)), curve.line((14.3 * k, 13.5 * k)), curve.line((1.7 * k, 13.5 * k)), curve.close(),
    curve.move((8 * k, 6.8 * k)), curve.line((8 * k, 9.7 * k)), curve.move((8 * k, 11.6 * k)), curve.line((8 * k, 11.7 * k)))
}
#let arrow = {
  let k = 2.8mm / 24
  icon(2.8mm, 2 * k, soft, curve.move((4 * k, 12 * k)), curve.line((20 * k, 12 * k)), curve.move((14 * k, 6 * k)), curve.line((20 * k, 12 * k)), curve.line((14 * k, 18 * k)))
}

// ---- Charts, in the design's units
#let W = main-w / u
#let label(x, y, body, anchor: center, ..more) = context {
  let t = text(size: 8pt, fill: soft, top-edge: "baseline", bottom-edge: "baseline", ..more, body)
  let w = measure(t).width
  place(top + left, dx: x * u - (if anchor == center { w / 2 } else if anchor == right { w } else { 0pt }), dy: y * u, t)
}
#let caption(name, more) = p(9pt, 1.4, { text(weight: 600, name); " "; text(fill: soft, more) })

#let strip(c) = {
  let n = c.days.len()
  let w = W / n
  let H = 34
  let marks = (1, 8, 15, 22, n)
  let body = for (i, s) in c.days.enumerate() {
    let day = i + 1
    let bar(..more) = place(top + left, dx: (i * w + 1) * u, rect(width: (w - 2) * u, height: H * u, radius: 1.8 * u, stroke: none, ..more))
    if s == "none" {
      place(top + left, dx: (i * w + 1) * u, dy: 0.6 * u, rect(width: (w - 2) * u, height: (H - 1.2) * u, radius: 1.8 * u, fill: none,
        stroke: (paint: rgb("#7d868a"), thickness: 0.8 * u, dash: (2.4 * u, 2 * u))))
    } else if s == "up" { bar(fill: tint) } else if s == "down" { bar(fill: ink) }
    let down = s == "down"
    let near = range(calc.max(0, i - 1), calc.min(n, i + 2)).any(j => j != i and c.days.at(j) == "down")
    if down or (day in marks and not near and s != "later") {
      label((i + 0.5) * w, H + 14, str(day), ..if down { (weight: 600, fill: ink) })
    }
  }
  let key(shape, name) = box({ pdf.artifact(box(baseline: 0.6mm, shape)); h(1.6mm); name })
  let sample(..more) = rect(width: 2.6mm, height: 3.6mm, radius: 0.5mm, stroke: none, ..more)
  let keys = (key(sample(fill: tint), "Up at every check"),)
  if "down" in c.days { keys.push(key(sample(fill: ink), c.down)) }
  if "none" in c.days { keys.push(key(sample(stroke: (paint: rgb("#7d868a"), thickness: 0.6pt, dash: (1.8pt, 1.5pt))), "Not measured")) }
  figure(alt: c.alt, kind: "chart", supplement: none, stack(
    caption("Uptime by day", c.sub), 2.2mm,
    block(width: 100%, height: (H + 18) * u, body), 2mm,
    p(8.5pt, 1.4, text(fill: soft, keys.join(h(5mm)))),
  ))
}

#let line-chart(c) = {
  let (R, L, H) = (92, 24, 104)
  let most = calc.max(..c.points.map(q => q.at(1)), if c.before != none { c.before } else { 0 })
  let peak = calc.max(1.5, calc.ceil((most + 0.05) * 2) / 2)
  let x(day) = L + (day - 1) / (c.days - 1) * (W - L - R)
  let y(v) = 6 + (1 - v / peak) * (H - 6)
  let every = if peak > 20 { 10 } else if peak > 8 { 5 } else if peak > 4 { 2 } else if peak > 2 { 1 } else { 0.5 }
  let across(yy, ..more) = place(top + left, curve(stroke: more.named(), curve.move((L * u, yy * u)), curve.line(((W - R) * u, yy * u))))
  let last = c.points.last()
  let body = {
    let v = 0
    while v <= peak + 0.001 {
      across(y(v), paint: if v == 0 { rgb("#8b9397") } else { hair }, thickness: 0.7 * u)
      label(L - 7, y(v) + 3.4, if v == 0 { "0" } else if every < 1 { str(calc.floor(v)) + if calc.rem(v, 1) == 0 { ".0" } else { ".5" } } else { str(v) }, anchor: right)
      v += every
    }
    for day in (1, 8, 15, 22, c.days) { label(x(day), H + 15, str(day)) }
    let ye = y(last.at(1))
    if c.before != none {
      let yp = y(c.before)
      across(yp, paint: ink, thickness: 0.9 * u, dash: (3 * u, 3 * u))
      let t = if calc.abs(yp - ye) < 28 { ye + if yp <= ye { -28 } else { 28 } } else { yp }
      label(W - R + 9, t - 1, c.before-name, anchor: left)
      label(W - R + 9, t + 10, c.before-text, anchor: left, weight: 600, fill: ink)
    }
    // A day nobody measured breaks the line: nothing is drawn across it.
    let (piece, pieces) = ((), ())
    for q in c.points {
      if piece.len() > 0 and q.at(0) != piece.last().at(0) + 1 { pieces.push(piece); piece = () }
      piece.push(q)
    }
    pieces.push(piece)
    for q in pieces {
      if q.len() == 1 {
        place(top + left, dx: (x(q.first().at(0)) - 1.4) * u, dy: (y(q.first().at(1)) - 1.4) * u, circle(radius: 1.4 * u, fill: words, stroke: none))
      } else {
        place(top + left, curve(stroke: (paint: words, thickness: 2 * u, cap: "round", join: "round"),
          curve.move((x(q.first().at(0)) * u, y(q.first().at(1)) * u)), ..q.slice(1).map(a => curve.line((x(a.at(0)) * u, y(a.at(1)) * u)))))
      }
    }
    place(top + left, dx: (x(last.at(0)) - 4.1) * u, dy: (ye - 4.1) * u, circle(radius: 4.1 * u, fill: white, stroke: none))
    place(top + left, dx: (x(last.at(0)) - 2.7) * u, dy: (ye - 2.7) * u, circle(radius: 2.7 * u, fill: words, stroke: none))
    label(W - R + 9, ye - 1, c.last-name, anchor: left)
    label(W - R + 9, ye + 10, c.last-text, anchor: left, weight: 600, fill: ink)
  }
  figure(alt: c.alt, kind: "chart", supplement: none, stack(
    caption("Time for the home page to answer", "seconds, average of each day"), 2.2mm,
    block(width: 100%, height: (H + 19) * u, body),
  ))
}

// ---- Parts of a section
#let say(runs) = p(11pt, 1.5, rich(runs))
#let part(q) = {
  if q.kind == "say" { say(q.runs) } else if q.kind == "words" { p(9pt, 1.5, text(fill: soft, rich(q.runs))) } else if q.kind == "strip" { strip(q) } else if q.kind == "line" { line-chart(q) } else if q.kind == "lead" { stack(spacing: 2.2mm, ..q.lines.map(l => p(12.5pt, 1.5, rich(l)))) } else if q.kind == "note" { p(11pt, 1.55, q.text) } else if q.kind == "next" {
    stack(spacing: 0.6mm, p(11pt, 1.45, weight: 600, q.title), ..if q.why != "" { (p(10pt, 1.5, fill: soft, q.why),) })
  } else if q.kind == "method" {
    grid(columns: (27mm, 1fr), column-gutter: 4mm, p(8.5pt, 1.5, weight: 600, q.what), p(8.5pt, 1.5, fill: soft, q.how))
  } else if q.kind == "made" {
    p(8.5pt, 1.5, fill: soft, { pdf.artifact(box(baseline: 0.6mm, image("/mark.svg", height: 3.4mm))); h(1.6mm); "Made with WP Sites HQ" })
  } else if q.kind == "problem" {
    let mark = if q.open == none { none } else if q.open { warn(3.4mm, ink) } else { tick(3.4mm, ink) }
    let body = stack(
      p(10.5pt, 1.45, weight: 600, q.title),
      ..if q.plain != "" { (p(10pt, 1.5, fill: soft, q.plain),) },
      ..if q.state.len() > 0 {
        (1.2mm, if mark == none { p(10pt, 1.5, rich(q.state)) } else {
          grid(columns: (3.4mm, 1fr), column-gutter: 1.8mm, pad(top: 0.9mm, mark), p(10pt, 1.5, rich(q.state)))
        })
      },
    )
    if q.open == true { block(width: 100%, inset: (x: 4mm, y: 3.4mm), stroke: 0.9pt + ink, radius: 1mm, body) } else { body }
  }
}
// The space above a part, by what comes before it.
#let above(before, q) = {
  if before == none { 0mm } else if q.kind == "words" { if before.kind == "say" { 4mm } else { 2.4mm } } else if q.kind == "made" { 2.5mm } else if q.kind == "problem" { 3mm } else if before.kind == "say" { 4mm } else { 0mm }
}
#let below(q) = if q.kind == "problem" { 4mm } else if q.kind == "next" { 4.2mm } else if q.kind == "note" { 2.2mm } else if q.kind == "method" { 1.6mm } else { 0mm }
#let group(parts, last) = {
  let out = ()
  let before = none
  for q in parts {
    out.push(above(before, q))
    out.push(part(q))
    before = q
  }
  if not (last and before.kind == "note") { out.push(below(before)) }
  block(width: 100%, stack(..out))
}

// ---- Tables. Widths are the design's columns with the gap after each one.
#let shapes = (
  updates: (cols: (1fr, 32mm, 15mm, 16mm), gap: 3mm, right: (2, 3)),
  outages: (cols: (26mm, 1fr, 27mm), gap: 4mm, right: (2,)),
  posts: (cols: (26mm, 1fr), gap: 4mm, right: ()),
  compare: (cols: (1fr, 28mm, 28mm, 26mm), gap: 4mm, right: (1, 2, 3)),
  searches: (cols: (1fr, 18mm, 32mm), gap: 4mm, right: (1, 2)),
  glance: (cols: (1fr, 28mm, 18mm, 38mm, 17mm), gap: 4mm, right: (1, 2, 4)),
)
#let cell(c, size: 9.5pt) = {
  if c.kind == "empty" {} else if c.kind == "version" {
    p(size, 1.45, { text(fill: soft, c.from); h(1.6mm); box(baseline: 0.35mm, arrow); h(1.6mm); c.to })
  } else {
    let mark = if c.mark == "open" { box(baseline: 0.5mm, warn(3.2mm, ink)); h(1.4mm) } else if c.mark == "fixed" { box(baseline: 0.5mm, tick(3.2mm, ink)); h(1.4mm) }
    let body = { mark; rich(c.runs) }
    if c.small != "" { stack(p(size, 1.45, body), p(8.5pt, 1.45, fill: soft, c.small)) } else { p(size, 1.45, body) }
  }
}
#let table-of(kind, head, rows, total: false) = {
  let s = shapes.at(kind)
  let last = s.cols.len() - 1
  let cols = s.cols.enumerate().map(((i, w)) => if i == last or w == 1fr { w } else { w + s.gap })
  let look(i, head, rule) = (
    align: if i in s.right { right } else { left },
    stroke: if head { none } else { (top: rule) },
    inset: (
      left: if kind == "glance" and i == 3 { 5mm } else { 0mm },
      right: if i == last { 0mm } else { s.gap },
      top: if head { 0pt } else { 1.55mm + 0.5pt },
      bottom: 1.55mm,
    ),
  )
  let out = ()
  if head != none {
    out.push(table.header(repeat: false, ..head.enumerate().map(((i, h)) => table.cell(..look(i, true, none), p(8.5pt, 1.45, fill: soft, h)))))
  }
  for (r, row) in rows.enumerate() {
    let rule = if total and r == rows.len() - 1 { 0.9pt + ink } else { 0.5pt + hair }
    for (i, c) in row.enumerate() { out.push(table.cell(..look(i, false, rule), cell(c))) }
  }
  block(width: 100%, table(columns: cols, ..out))
}

// ---- Rows: what is measured and laid out on pages. A row keeps to the next one with `keep`.
#let section-title(name, level) = if level == none { p(10.5pt, 1.4, weight: 600, name) } else {
  heading(level: level, set-in(10.5pt, 1.4, weight: 600, name))
}
/// Rows of one section, side title and main column together.
#let section-rows(s, level, of) = {
  let blocks = s.groups.map(g => (parts: g))
  let table = s.table
  let n = blocks.len() + if table != none { 1 + table.rows.len() } else { 0 }
  let out = ()
  for (i, b) in blocks.enumerate() {
    let last = i == n - 1
    out.push((what: "group", s: s, level: level, of: of, parts: b.parts, first: i == 0, last: last, keep: not last and (s.whole or i == 0)))
  }
  if table != none {
    out.push((what: "head", s: s, level: level, of: of, first: blocks.len() == 0, last: false, keep: true))
    for (r, row) in table.rows.enumerate() {
      let last = r == table.rows.len() - 1
      out.push((what: "row", s: s, level: level, of: of, row: row, first: false, last: last, keep: not last and (r == 0 or r == table.rows.len() - 2)))
    }
  }
  out
}
#let TOP = 0.5pt + 4.6mm
#let main-of(r) = if r.what == "group" { group(r.parts, r.last) } else if r.what == "head" { table-of(r.s.table.kind, r.s.table.head, ()) } else { table-of(r.s.table.kind, none, (r.row,)) }

#let ledger(f, last) = block(width: 100%, stroke: (top: 0.5pt + hair), inset: (top: 0.5pt, bottom: if last { 8mm } else { 0mm }),
  grid(columns: (side-w, main-w), column-gutter: 6mm,
    pad(top: 4.3mm, p(10pt, 1.5, weight: 600, f.name)),
    grid(columns: (52mm, 1fr), column-gutter: 6mm, align: bottom, inset: (top: 2.1mm, bottom: 2.4mm),
      p(19pt, 1.15, face: display, weight: 600, tracking: -0.02em, f.value.map(v => if v.big { v.t } else {
        text(font: sans, size: 10pt, weight: 500, tracking: 0pt, v.t)
      }).join() + box(width: 0pt, height: 1.15 * 19pt, baseline: 0.205 * 19pt)), // As high as a big figure, so words alone line up too.
      p(10pt, 1.5, fill: soft, f.before))))

// The largest of the sizes at which the longest word of a name still fits.
#let name-size(name, sizes, width, tracking) = {
  let fits(size) = name.split(regex("[ \\u{200b}]")).all(w => measure(text(font: display, weight: 600, size: size, tracking: tracking, w)).width <= width)
  sizes.find(fits)
}
#let cut(s, width) = {
  let w(t) = measure(text(size: 8.5pt, t)).width
  if w(s) <= width { return s }
  let c = s.clusters()
  while c.len() > 1 and w(c.join() + "…") > width { let _ = c.pop() }
  c.join() + "…"
}

#let cover = context {
  let long = d.client.clusters().len()
  let first = if long > 46 { 23pt } else if long > 22 { 30pt } else { 42pt }
  let track = if first == 42pt { -0.03em } else if first == 30pt { -0.02em } else { -0.015em }
  let size = name-size(d.client, (42pt, 30pt, 23pt, 18pt, 14pt).filter(s => s <= first), full, track)
  if size == none { size = 14pt }
  let high = if d.tall { 1.34 } else if size == 42pt { 1.04 } else if size == 30pt { 1.12 } else { 1.18 }
  let month-high = if size == 42pt { 1.1 } else if size == 30pt { 1.12 } else { 1.18 }
  stack(
    block(width: 100%, height: 12mm, inset: (top: 1mm), grid(columns: (1fr, auto), column-gutter: 10mm, align: horizon,
      block(height: 11mm, align(horizon, if d.brand.logo != "" {
        // As tall as the line, or as wide as it may be: never a box around it, which would move it off the margin.
        let logo(..size) = image("/logo." + d.brand.logo, alt: if d.brand.name != "" { d.brand.name } else { "Logo" }, ..size)
        context if measure(logo(height: 11mm)).width > 80mm { logo(width: 80mm) } else { logo(height: 11mm) }
      } else if d.brand.name != "" { p(15pt, 1.2, face: display, weight: 600, tracking: -0.01em, d.brand.name) })),
      p(9.5pt, 1.5, fill: soft, "Website report"))),
    13mm,
    title(set-in(size, high, face: display, weight: 600, tracking: if d.tall { 0pt } else { track }, d.client)),
    p(size, month-high, face: display, weight: 300, tracking: track, fill: words, d.month),
    4.5mm,
    p(10pt, 1.5, fill: soft, d.covers),
    9mm,
  )
}
#let site-head(s, small, ruled) = context {
  let sizes = if small { (18pt, 15pt, 12pt) } else { (25pt, 18pt, 15pt, 12pt) }
  let size = name-size(s.name, sizes, full, -0.025em)
  if size == none { size = 12pt }
  let high = if s.tall { 1.35 } else if size == 25pt { 1.12 } else { 1.2 }
  block(width: 100%, stroke: if ruled { (top: 0.9pt + ink) }, inset: (top: 6mm, bottom: 7mm), stack(
    heading(level: 1, set-in(size, high, face: display, weight: 600, tracking: if s.tall { 0pt } else if size == 25pt { -0.025em } else { -0.015em }, s.name)),
    1.6mm,
    p(10pt, 1.5, fill: soft, rich(s.address)),
  ))
}
#let glance-head(more) = block(width: 100%, inset: (top: 6mm, bottom: 7mm), stack(
  ..if more { (p(18pt, 1.2, face: display, weight: 600, tracking: -0.015em, "All sites at a glance, continued"),) } else {
    (heading(level: 1, set-in(25pt, 1.12, face: display, weight: 600, tracking: -0.025em, "All sites at a glance")), 1.6mm, p(10pt, 1.5, fill: soft, rich(d.glance.say)))
  }))

#let rows = {
  let out = ((what: "cover", keep: true, page: false, of: none),)
  out += section-rows(d.summary, 1, none)
  for (i, f) in d.figures.enumerate() {
    out.push((what: "figure", f: f, first: i == 0, last: i == d.figures.len() - 1, keep: i < d.figures.len() - 1, of: none))
  }
  if d.note != none { out += section-rows(d.note, 1, none) }
  if d.glance != none {
    let n = d.glance.rows.len()
    out.push((what: "glance", keep: true, page: true, of: none))
    out.push((what: "glance-head", keep: true, of: none))
    for (i, r) in d.glance.rows.enumerate() { out.push((what: "glance-row", row: r, last: i == n - 1, keep: i == 0 or i == n - 2, of: none)) }
  }
  let many = d.glance != none
  for (i, s) in d.sites.enumerate() {
    out.push((what: "site", s: s, small: many, keep: true, page: not many or i == 0, of: none))
    for x in s.sections { out += section-rows(x, 2, if many { s.name } else { none }) }
  }
  for s in d.back { out += section-rows(s, 1, none) }
  out
}

#let height-of(r) = {
  let tall(body, w) = measure(block(width: w, body)).height
  if r.what == "cover" { tall(cover, full) } else if r.what == "figure" { tall(ledger(r.f, r.last), full) } else if r.what == "glance" { tall(glance-head(false), full) } else if r.what == "glance-head" { tall(table-of("glance", d.glance.head, ()), full) } else if r.what == "glance-row" { tall(table-of("glance", none, (r.row,)), full) } else if r.what == "site" { tall(site-head(r.s, r.small, false), full) } else {
    let h = tall(main-of(r), main-w) + if r.what == "head" and not r.first { 4mm } else { 0mm }
    if r.first { h = calc.max(h, tall(section-title(r.s.title, none), side-w)) + TOP }
    h + if r.last { 8mm } else { 0mm }
  }
}

/// The rows of one section that share a page, as one grid: its tables stay whole tables.
#let section-block(rs, continued, end) = {
  let r = rs.first()
  let s = r.s
  let parts = ()
  let table-rows = ()
  let head = none
  for (i, x) in rs.enumerate() {
    if x.what == "group" { parts.push(group(x.parts, x.last)) } else if x.what == "head" { head = s.table.head; if not x.first { parts.push(4mm) } } else { table-rows.push(x.row) }
  }
  if continued and table-rows.len() > 0 { head = s.table.head }
  if head != none { parts.push(table-of(s.table.kind, head, table-rows)) }
  let top = r.first or continued
  block(width: 100%, stroke: if top { (top: 0.5pt + hair) }, inset: (top: if top { TOP } else { 0pt }, bottom: if rs.last().last and not end { 8mm } else { 0mm }),
    grid(columns: (side-w, main-w), column-gutter: 6mm,
      if continued { section-title(s.title + ", continued", none) } else { section-title(s.title, r.level) },
      stack(..parts)))
}

#let page-body(rs) = {
  let i = 0
  let out = ()
  while i < rs.len() {
    let r = rs.at(i)
    if "s" in r and r.what != "site" {
      let j = i
      while j + 1 < rs.len() and rs.at(j + 1).what in ("group", "head", "row") and not rs.at(j + 1).first { j += 1 }
      out.push(section-block(rs.slice(i, j + 1), not r.first, j + 1 == rs.len()))
      i = j + 1
    } else if r.what in ("glance-head", "glance-row") {
      let j = i
      while j + 1 < rs.len() and rs.at(j + 1).what == "glance-row" { j += 1 }
      if r.what == "glance-row" { out.push(glance-head(true)) }
      let body = rs.slice(i, j + 1).filter(x => x.what == "glance-row")
      out.push(table-of("glance", d.glance.head, body.map(x => x.row), total: body.last().last))
      i = j + 1
    } else {
      out.push(if r.what == "cover" { cover } else if r.what == "figure" { ledger(r.f, r.last and i + 1 < rs.len()) } else if r.what == "glance" { glance-head(false) } else { site-head(r.s, r.small, i > 0) })
      i += 1
    }
  }
  out.join()
}

#let sheet(rs, first, of) = page(
  margin: (top: 17mm, x: 20mm, bottom: 20mm),
  background: if first { place(top + left, rect(width: 100%, height: 7mm, fill: accent, stroke: if d.brand.pale { (bottom: 0.75pt + rgb("#b9bfbc")) } else { none })) },
  header-ascent: 0pt,
  footer-descent: 0pt,
  header: if not first {
    context place(top + left, dy: 9mm, block(width: 100%, {
      let right = text(size: 8.5pt, fill: soft, d.month)
      let left = d.client + if of != none { ": " + of } else { "" }
      set-in(8.5pt, 1.4, fill: soft, grid(columns: (1fr, auto), column-gutter: 8mm, cut(left, full - 8mm - measure(right).width), d.month))
    }))
  },
  footer: context place(bottom + left, dy: -10mm, block(width: 100%, stroke: (top: 0.5pt + hair), inset: (top: 2.6mm + 0.5pt), {
    let of = "Page " + str(counter(page).get().first()) + " of " + str(counter(page).final().first())
    set-in(8.5pt, 1.4, fill: soft, grid(columns: (1fr, auto), column-gutter: 8mm, cut(d.foot, full - 8mm - measure(text(size: 8.5pt, of)).width), of))
  })),
  page-body(rs),
)

// Lays the rows out on pages. A heading, a chart, a table's head and its first two rows never part.
#context {
  let high = rows.map(height-of)
  let room = ph - 37mm
  let tail = 8mm
  let (pages, names, y) = (((),), (none,), 0pt)
  for (i, r) in rows.enumerate() {
    let (need, j) = (high.at(i), i)
    while rows.at(j).keep and j + 1 < rows.len() { j += 1; need += high.at(j) }
    // The space under a section may fall off the page; its words may not.
    let off = y + calc.min(need, room) - (if rows.at(j).at("last", default: false) { tail } else { 0pt }) > room
    // A site starts a new page, unless this one has barely begun.
    if pages.last().len() > 0 and ((r.at("page", default: false) and y > room * 0.36) or off) {
      pages.push(())
      names.push(r.of)
      y = 0pt
      // What a carried on section repeats: its rule and name, and its table's head.
      if r.what == "glance-row" { y = 34mm } else if "s" in r and r.what != "site" and not r.first {
        y = TOP + if r.what == "row" { 7mm } else { 0mm }
      }
    }
    pages.last().push(r)
    y += high.at(i)
  }
  for (i, rs) in pages.enumerate() { sheet(rs, i == 0, names.at(i)) }
}
