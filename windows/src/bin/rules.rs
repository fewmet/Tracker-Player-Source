//! Only holds the parts until the app itself uses them, so their tests run.
#![allow(dead_code)]
#[path = "../cache.rs"]
mod cache;
#[path = "../designer.rs"]
mod designer;
#[path = "../net.rs"]
mod net;
#[path = "../rules/mod.rs"]
mod rules;
#[path = "../site.rs"]
mod site;
#[path = "../store.rs"]
mod store;
fn main() {}
