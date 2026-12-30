//! What Glint asks of Linux. Each module here has the name of the shared one it serves. Those in
//! which nothing is shared are chosen in `src/lib.rs` instead.
pub(crate) mod file_actions;
pub(crate) mod file_order;
pub(crate) mod fonts;
pub(crate) mod icons;
pub(crate) mod lang;
pub(crate) mod motion;
pub(crate) mod photo_loader;
pub(crate) mod portal;
pub(crate) mod print;
#[cfg(feature = "self-test")]
pub(crate) mod self_test;
pub(crate) mod slideshow;
pub(crate) mod text;
pub(crate) mod title_bar;
pub(crate) mod window_state;
pub(crate) mod x11;
