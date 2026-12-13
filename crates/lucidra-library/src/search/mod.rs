// SPDX-License-Identifier: GPL-3.0-or-later
//! Search (docs/specs/search.md, PLAN.md §6, §7): the query language and the FTS5 index.
//! `lexer` splits the text, `parse` makes the tree (`ast`), `sql` makes parameterised SQL, `run`
//! asks the catalog, `fts` keeps the index in step with the assets and `worker` is the thread that
//! answers the app. Nothing here runs on the UI thread.
pub mod ast;
pub mod fts;
pub mod lexer;
pub mod parse;
pub mod run;
pub mod sql;
pub mod worker;

pub use ast::Query;
pub use parse::parse;

#[cfg(test)]
mod lexer_tests;
#[cfg(test)]
mod parse_tests;
#[cfg(test)]
mod run_tests;
#[cfg(test)]
mod sql_tests;
