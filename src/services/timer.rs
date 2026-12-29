//! Focus timer & stopwatch Live Activity service.

use crate::state::{TimerMode, TimerSnapshot};
use std::time::Instant;
use windows::Win32::System::Diagnostics::Debug::MessageBeep;
use windows::Win32::UI::WindowsAndMessaging::MB_ICONASTERISK;

pub struct TimerController {
    last_tick: Instant,
}

impl TimerController {
    pub fn new() -> Self {
        Self {
            last_tick: Instant::now(),
        }
    }

    pub fn set_mode(&mut self, state: &mut TimerSnapshot, mode: TimerMode) {
        self.reset(state);
        state.mode = mode;
    }

    pub fn set_preset_minutes(&mut self, state: &mut TimerSnapshot, minutes: i32) {
        let secs = (minutes.max(1) as f64) * 60.0;
        state.mode = TimerMode::Countdown;
        state.total_sec = secs;
        state.remaining_sec = secs;
        state.running = false;
        state.active = false;
    }

    pub fn adjust_minutes(&mut self, state: &mut TimerSnapshot, delta_min: i32) {
        if state.mode != TimerMode::Countdown {
            return;
        }
        let new_rem = (state.remaining_sec + (delta_min as f64) * 60.0).max(60.0);
        state.remaining_sec = new_rem;
        if !state.active || new_rem > state.total_sec {
            state.total_sec = new_rem;
        }
    }

    pub fn start_or_toggle(&mut self, state: &mut TimerSnapshot) {
        if state.running {
            state.running = false;
        } else {
            if state.mode == TimerMode::Countdown && state.remaining_sec <= 0.5 {
                state.remaining_sec = state.total_sec;
            }
            state.active = true;
            state.running = true;
            self.last_tick = Instant::now();
        }
    }

    pub fn reset(&mut self, state: &mut TimerSnapshot) {
        state.running = false;
        state.active = false;
        state.remaining_sec = state.total_sec;
        state.elapsed_sec = 0.0;
    }

    /// Returns `(changed, finished_just_now)`.
    pub fn tick(&mut self, state: &mut TimerSnapshot) -> (bool, bool) {
        if !state.running {
            self.last_tick = Instant::now();
            return (false, false);
        }
        let now = Instant::now();
        let dt = now.duration_since(self.last_tick).as_secs_f64();
        self.last_tick = now;

        match state.mode {
            TimerMode::Stopwatch => {
                state.elapsed_sec += dt;
                (true, false)
            }
            TimerMode::Countdown => {
                state.remaining_sec = (state.remaining_sec - dt).max(0.0);
                if state.remaining_sec <= 0.0 {
                    state.running = false;
                    state.active = false;
                    unsafe {
                        let _ = MessageBeep(MB_ICONASTERISK);
                    }
                    (true, true)
                } else {
                    (true, false)
                }
            }
        }
    }
}
