//! The site's rules: which songs show, how titles read, what plays next, when words are sung.
//! The tests compare every one of them with the answers the site itself gives (fixtures).

pub mod design;
pub mod design_sync;
pub mod lyrics;
pub mod path;
pub mod queue;
pub mod saved;
pub mod song;
pub mod text;
pub mod titles;

#[cfg(test)]
mod tests;
