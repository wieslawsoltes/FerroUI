//! A show that runs, as macros see it.

use crate::show::{ShowSession, ShowTool};
use ferroui_presentation::show::Curtain;
use ferroui_presentation_automation::{Show, ShowState};
use std::rc::Rc;

/// The numbers of `PpSlideShowPointerType`.
mod pointer {
    pub const ARROW: i32 = 1;
    pub const PEN: i32 = 2;
    pub const ERASER: i32 = 5;
}

pub(super) struct RunningShow(pub Rc<ShowSession>);

impl Show for RunningShow {
    fn slide(&self) -> Option<usize> {
        self.0.slide()
    }

    fn position(&self) -> usize {
        self.0.read(|show| show.position()) + 1
    }

    fn next(&self) {
        self.0.next();
    }

    fn previous(&self) {
        self.0.previous();
    }

    fn first(&self) {
        self.0.go_to_first();
    }

    fn last(&self) {
        self.0.go_to_last();
    }

    fn go_to(&self, slide: usize, resets: bool) {
        self.0.act(|show, renderer| match resets {
            true => show.go_to(renderer, slide),
            false => show.go_back_to(renderer, slide),
        });
    }

    fn exit(&self) {
        self.0.end();
    }

    fn state(&self) -> ShowState {
        self.0.read(|show| match show.curtain() {
            Curtain::Black => ShowState::Black,
            Curtain::White => ShowState::White,
            Curtain::None if show.is_over() => ShowState::Done,
            Curtain::None if show.is_paused() => ShowState::Paused,
            Curtain::None => ShowState::Running,
        })
    }

    fn set_state(&self, state: ShowState) {
        let curtain = match state {
            ShowState::Black => Curtain::Black,
            ShowState::White => Curtain::White,
            _ => Curtain::None,
        };
        if self.0.read(|show| show.curtain()) != curtain {
            // Without a curtain, the one that is there goes.
            let own = if curtain == Curtain::None { self.0.read(|show| show.curtain()) } else { curtain };
            self.0.toggle_curtain(own);
        }
        let is_paused = state == ShowState::Paused;
        if matches!(state, ShowState::Paused | ShowState::Running) && self.0.read(|show| show.is_paused()) != is_paused
        {
            self.0.toggle_paused();
        }
    }

    fn clicks(&self) -> (usize, usize) {
        self.0.read(|show| show.clicks())
    }

    fn go_to_click(&self, click: usize) {
        self.0.act(|show, _| show.go_to_click(click));
    }

    fn elapsed(&self) -> (f64, f64) {
        let slide = self.0.slide_time();
        (slide / 1_000.0, self.0.elapsed() / 1_000.0)
    }

    fn reset_time(&self) {
        self.0.restart_slide_time();
    }

    fn last_viewed(&self) -> Option<usize> {
        self.0.read(|show| show.viewed().iter().rev().nth(1).copied())
    }

    fn pointer(&self) -> i32 {
        match self.0.tool() {
            ShowTool::Arrow | ShowTool::Laser => pointer::ARROW,
            ShowTool::Pen | ShowTool::Highlighter => pointer::PEN,
            ShowTool::Eraser => pointer::ERASER,
        }
    }

    fn set_pointer(&self, pointer: i32) {
        self.0.set_tool(match pointer {
            pointer::PEN => ShowTool::Pen,
            pointer::ERASER => ShowTool::Eraser,
            _ => ShowTool::Arrow,
        });
    }

    fn erase(&self) {
        self.0.clear_ink();
    }

    fn go_to_show(&self, name: &str) -> Result<(), String> {
        let shows = self.0.presentation().custom_shows();
        let own = shows.iter().find(|own| own.name.eq_ignore_ascii_case(name));
        let id = own.ok_or("There is no custom show with this name.")?.id;
        self.0.act(|show, renderer| show.go_to_custom_show(renderer, id, false));
        Ok(())
    }
}
