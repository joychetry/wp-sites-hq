# Data folders of released versions

`<version>.sql` is the database of a data folder that this version filled itself, against four
made-up sites on 127.0.0.1. `src/store/upgrade_tests.rs` opens each with the version you are
working on and compares every row. Names, addresses, passwords and tokens are made up, and the
key its sign-ins are encrypted with is 32 bytes of 7.

Versions 0.7.0 to 0.7.2 have the same tables (schema 11). They knew no alerts, update rules,
queued updates, channels, backups, scheduled reports or list of past reports, so there are none in it.

The rows a site on 127.0.0.1 can't bring about (a domain's end, PageSpeed) and two days of
five-minute checks were written with the statements of that version; everything else was made
through its own functions. One job was cut off in the middle, as when the app is killed.

## Adding a version

After a release whose tables changed:

1. `git worktree add --detach <folder> v<version>`
2. Copy `fill.rs` there as `crates/core/src/connect/seed.rs`, and add `#[cfg(test)] mod seed;`
   at the end of `crates/core/src/connect.rs`. Add to it what this version stores and the ones
   before didn't.
3. `SEED_OUT=<empty folder> cargo test -p monks-core --lib connect::seed` writes `monks.db` and
   the addresses of the four sites (`urls`) there.
4. `sqlite3 monks.db .dump`, with the addresses replaced by `http://127.0.0.1:10001` to `10004`,
   and `PRAGMA user_version = <schema>;` as the last line.
5. Name the file in `MADE` in `upgrade_tests.rs`.
