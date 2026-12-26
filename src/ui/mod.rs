//! The installer window. view.rs says what a page holds, draw.rs paints it, window.rs turns clicks and keys into
//! actions.rs, and state.rs collects what a page needs to know.
mod actions;
mod draw;
mod flower;
mod state;
mod view;
mod window;

pub(crate) use draw::{argb, lerp, page, wide};
pub(crate) use state::ready;
pub(crate) use view::{Box4, Id, POPUP_H, POPUP_W, View, popup};
pub(crate) use window::{at, open, scale, with_ui};
#[cfg(debug_assertions)]
pub(crate) use window::shots;
use crate::*;
pub(crate) use actions::open_as_user;
use {actions::*, draw::Ui, state::*, view::*};
