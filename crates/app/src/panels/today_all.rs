//! See all: a page of its own, so that Back and Esc go to Today. The data and the callbacks are those of today.rs.

use super::Def;

pub const DEF: Def = Def { fill: super::today::DEF.fill, closed: super::today::closed, ..Def::NONE };
