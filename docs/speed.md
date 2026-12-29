# How it does with 300 sites

Measured on 29 December 2026 on a Linux desktop with a Ryzen 5 2400G (4 cores, 8 threads),
13 GB of memory and an SSD, with a release build. The 300 sites are made up and answer on the
same computer after 30 ms each. Each has 40 plugins; there are 60 clients, 9000 backups in the
lists, 730 jobs, 720 reports, 62 days of checks every 5 minutes and a year of days.

## Measure it yourself

```sh
cargo build --release -p monks-core --example fleet
F=target/release/examples/fleet
$F serve &             # the sites; stays until you stop it
$F make /tmp/fleet     # the data folder, about a minute and a half and 1 GB of disk while it is made
$F time /tmp/fleet     # start, and each list of the main screens, slowest first
$F run /tmp/fleet 1    # an hour of checks one right after the other, about 4 minutes; 0: the first quarter
$F idle /tmp/fleet 600 # the background work by the real clock

cd ui && npx playwright test perf   # every main screen with 300 sites, against the mock core
```

It uses a key of its own and never your keychain or your data folder.

## The core

| | Before | Now |
|---|---|---|
| Start until it answers | 35 ms | 38 ms |
| `monitors_list`, nothing new since it was last read | 3553 ms | 18 ms |
| `monitors_list`, every site counted again | 3553 ms | 140 ms |
| `jobs_list` (the last 20, five of them on every site) | 81 ms | 49 ms |
| `backups_list` (3.3 MB) | 42 ms | 43 ms |
| `inventory_list` (2.1 MB) | 14 ms | 11 ms |
| Alerts brought up to date | 12 ms | 12 ms |
| `sites_list` | 11 ms | 9 ms |
| `schedules_list` | 5 ms | 7 ms |
| Every other list | under 3 ms | under 3 ms |
| First round of home pages, 5 sites down | 266 s | 68 s |

"Before" is the version before 29 December 2026. A minute of the first round is the wait before a site
that doesn't answer is called down. Later rounds take 8 to 9 seconds. A round is due every
5 minutes, so with 300 sites the app checks home pages about 3% of the time.

- **Requests at once:** 8 at most, 2 to one site (`crates/core/src/net.rs`).
- **While it checks**, a small request of the window waits 0.1 ms in the middle, over 0.2 s one time in
  100, and 0.8 s at the longest: each result is written to the disk before the next, and others wait for that.
  The monitoring and job lists are read off the window's thread.
- **Memory:** 18 MB at the start, 74 MB after the first quarter of an hour of checks, 93 to 100 MB
  after an hour, 96 to 106 MB in each of the five hours after that. It levels off.
- **Idle,** by the real clock with 300 sites: 15 seconds of processor time in the first minute, 7 for each round
  every 5 minutes (about 2% of one core), and under 0.4 a minute in between.
- **The database** is 324 MB. Reckoned: 62 days of checks every 5 minutes are 17,856 rows a site
  (older ones are deleted), 5.4 million for 300, at 56 bytes with their two indexes: 300 MB. All the rest
  is 25 MB, and grows by about 10 MB a year; days and scans go after 25 months, jobs and the activity log stay.
- **The first start after an update** that changes the database copies it first: 7.5 seconds for
  the copy and the new index of version 25 together, once.

## The window

Time until a screen is drawn, and the longest moment in which it answers nothing, in milliseconds. WebKitGTK is
what the app uses on Linux; both show the page of `?fixture=fleet300`, at 1440 by 900. They differ by
about a fifth from one run to the next.

| Screen | Chromium, drawn | longest | WebKitGTK 2.54, drawn | longest |
|---|---|---|---|---|
| Updates | 278 | 222 | 560 | 393 |
| Security | 199 | 126 | 510 | 368 |
| Sites | 249 | 202 | 487 | 369 |
| Backups | 340 | 235 | 464 | 215 |
| Clients | 317 | 163 | 414 | 284 |
| Monitoring | 191 | 144 | 389 | 307 |
| Reports, Past reports | 136 | 128 | 274 | 225 |
| AI | 102 | 84 | 261 | 125 |
| Themes | 133 | 111 | 220 | 161 |
| Overview | 91 | 80 | 190 | 162 |
| Settings | 165 | 147 | 169 | 111 |
| Plugins | 97 | 88 | 155 | 111 |
| Alerts (700 open) | 70 | 67 | 152 | 97 |
| Backups of one site | 117 | 107 | 148 | 112 |
| Reports | 77 | 66 | 126 | 92 |
| Content, Media, Users, Comments, Classic Monks, Site tools, Store | under 55 | under 75 | under 90 | under 80 |

A screen opened for the first time takes about 0.3 seconds more, as its code is loaded. When a check
comes in, a screen is drawn again in under 35 ms, Clients in about 100 (WebKitGTK).

What is left is drawing 300 rows at once. Drawing only those in view would end it, and would
have to keep the keys, the search in the page and the screen reader's row count working.
`ui/e2e/perf.spec.ts` holds every screen to 300 ms in Chromium, and each key, tick and check that comes in to 100.
