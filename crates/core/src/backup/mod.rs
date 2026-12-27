// SPDX-License-Identifier: GPL-3.0-or-later
//! Backups of a site's files and database, kept encrypted on this computer.

pub mod keys;
pub mod store;
#[cfg(test)]
mod store_tests;
