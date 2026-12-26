//! The installer window. view.rs says what a page holds, draw.rs paints it, motion.rs moves it, window.rs turns clicks
//! and keys into actions.rs, and state.rs collects what a page needs to know.
mod actions;
mod draw;
mod motion;
mod shell;
mod state;
mod view;
mod window;

pub(crate) use draw::{Moving, argb, lerp, page, wide};
pub(crate) use state::ready;
pub(crate) use view::{Box4, Id, POPUP_H, POPUP_W, View, popup};
pub(crate) use window::{at, open, scale, with_ui};
#[cfg(debug_assertions)]
pub(crate) use window::shots;
use crate::*;
use {actions::*, draw::Ui, motion::*, state::*, view::*};
