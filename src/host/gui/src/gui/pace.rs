//! When the next frame of the window is drawn (`M33-P10`). A burst is drawn at once. While many frames come, what nobody asked for (an agent that writes) is drawn ten times a second, which keeps the
//! processor free. What the person does is not held to that pace: a key, the wheel, the pointer, and a program in a terminal, which answers the keys through its own output. Before, a key typed
//! in a terminal was seen after 100 to 200 ms as soon as more than four came in a second, or while the program drew by itself, though a frame costs two.

use std::collections::VecDeque;
use std::time::{Duration, Instant};

use winit::event::WindowEvent;

use super::App;

/// Frames within a second that count as many.
const MANY: usize = 8;
/// The pace of what nobody asked for: ten frames a second (a frame of the first view takes about 35 ms where the processor is slow).
const QUIET: Duration = Duration::from_millis(100);
/// The pace of a page that moves (3D, a film): a picture put in place costs far less than a conversation that is laid out.
const PAGE: Duration = Duration::from_millis(30);
/// The least time between two frames that answer the person.
const QUICK: Duration = Duration::from_millis(8);
/// How long after a key or a move of the pointer the frames still answer it.
const ANSWERS: Duration = Duration::from_millis(400);

#[derive(Default)]
pub(crate) struct Pace {
    drawn: VecDeque<Instant>,
    cost: Duration,
    acted: Option<Instant>,
}

impl Pace {
    /// A frame begins.
    pub(crate) fn begun(&mut self, now: Instant) {
        self.drawn.push_back(now);
        self.forget(now);
    }

    /// What the last frame cost.
    pub(crate) fn took(&mut self, cost: Duration) {
        self.cost = cost;
    }

    /// Keeps the moment of what the person does.
    pub(crate) fn event(&mut self, event: &WindowEvent, now: Instant) {
        if matches!(event, WindowEvent::KeyboardInput { .. } | WindowEvent::Ime(_) | WindowEvent::MouseWheel { .. } | WindowEvent::MouseInput { .. } | WindowEvent::CursorMoved { .. }) {
            self.acted = Some(now);
        }
    }

    fn forget(&mut self, now: Instant) {
        while self.drawn.front().is_some_and(|t| now.duration_since(*t) > Duration::from_secs(1)) {
            self.drawn.pop_front();
        }
    }

    /// The time between two frames that answer the person: twice what one costs, so that drawing takes a third of one processor at the most.
    fn quick(&self) -> Duration {
        (self.cost * 2).clamp(QUICK, QUIET)
    }

    fn answers(&self, now: Instant) -> bool {
        self.acted.is_some_and(|t| now.duration_since(t) < ANSWERS)
    }
}

impl App {
    fn frame_gap(&self, now: Instant) -> Duration {
        if self.pace.answers(now) || self.terminal_active() {
            self.pace.quick()
        } else if self.browser_active() {
            PAGE
        } else {
            QUIET
        }
    }

    /// Until when the next frame waits; none when it is drawn now.
    pub(crate) fn frame_turn(&mut self, now: Instant) -> Option<Instant> {
        self.pace.forget(now);
        let last = *self.pace.drawn.back()?;
        let turn = last + self.frame_gap(now);
        (self.pace.drawn.len() >= MANY && now < turn).then_some(turn)
    }
}

#[cfg(test)]
#[path = "../../../../../tests/host/gui/unit/gui/pace_tests.rs"]
mod tests;
