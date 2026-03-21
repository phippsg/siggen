#![allow(dead_code)]

use crate::encoder::{ChannelId, EncoderEvent};

#[derive(Copy, Clone, PartialEq, Eq)]
pub enum MenuState {
    TuneFrequency,
    SelectWaveform,
    SelectStep,
}

#[derive(Copy, Clone, PartialEq, Eq)]
pub enum Waveform {
    None,
    Sine,
    Square,
    Triangle,
}

#[derive(Copy, Clone)]
pub struct ChannelState {
    pub menu: MenuState,
    pub waveform: Waveform,
    /// Index into `STEP_VALUES`.
    pub step_index: usize,
    pub frequency: u32,
}

impl ChannelState {
    pub const STEP_VALUES: [u32; 5] = [1, 10, 100, 1000, 10000];
    pub const MIN_FREQ: u32 = 1;
    pub const MAX_FREQ: u32 = 20_000;

    pub fn apply_rotation(&mut self, dir: i8) {
        // Start with the most important educational concept: `match` over
        // the current UI state drives which parameter rotation affects.
        match self.menu {
            MenuState::TuneFrequency => {
                let delta = self.step_value();
                if dir >= 1 {
                    self.frequency = self.frequency.saturating_add(delta);
                } else if dir <= -1 {
                    self.frequency = self.frequency.saturating_sub(delta);
                }
                self.frequency = self.frequency.clamp(Self::MIN_FREQ, Self::MAX_FREQ);
            }
            MenuState::SelectWaveform => {
                self.waveform = rotate_waveform(self.waveform, dir);
            }
            MenuState::SelectStep => {
                self.step_index = wrap_step_index(self.step_index, dir);
            }
        }
    }

    pub fn apply_button(&mut self) {
        self.menu = match self.menu {
            MenuState::TuneFrequency => MenuState::SelectWaveform,
            MenuState::SelectWaveform => MenuState::SelectStep,
            MenuState::SelectStep => MenuState::TuneFrequency,
        };
    }

    fn step_value(&self) -> u32 {
        // SAFETY/Correctness: `step_index` is always kept in-bounds by
        // `wrap_step_index()` when the user rotates in `SelectStep`.
        Self::STEP_VALUES[self.step_index]
    }
}

fn rotate_waveform(w: Waveform, dir: i8) -> Waveform {
    let idx = match w {
        Waveform::None => 0usize,
        Waveform::Sine => 1usize,
        Waveform::Square => 2usize,
        Waveform::Triangle => 3usize,
    };
    let len = 4i32;
    let delta = if dir >= 1 {
        1
    } else if dir <= -1 {
        -1
    } else {
        0
    };
    let new_idx = (idx as i32 + delta).rem_euclid(len);
    match new_idx {
        0 => Waveform::None,
        1 => Waveform::Sine,
        2 => Waveform::Square,
        _ => Waveform::Triangle,
    }
}

fn wrap_step_index(step_index: usize, dir: i8) -> usize {
    let len = ChannelState::STEP_VALUES.len() as i32;
    let cur = step_index as i32;
    let delta = if dir >= 1 {
        1
    } else if dir <= -1 {
        -1
    } else {
        0
    };
    let next = (cur + delta).rem_euclid(len);
    next as usize
}

impl Default for ChannelState {
    fn default() -> Self {
        Self {
            menu: MenuState::TuneFrequency,
            waveform: Waveform::Sine,
            step_index: 1, // 10
            frequency: 440,
        }
    }
}

#[derive(Copy, Clone)]
pub struct SignalGeneratorApp {
    pub ch1: ChannelState,
    pub ch2: ChannelState,
}

impl SignalGeneratorApp {
    pub fn handle_event(&mut self, event: EncoderEvent) {
        match event {
            EncoderEvent::Rotate { channel, dir } => {
                self.apply_rotation(channel, dir);
            }
            EncoderEvent::Button { channel } => {
                self.apply_button(channel);
            }
        }
    }

    fn apply_button(&mut self, channel: ChannelId) {
        match channel {
            ChannelId::Ch1 => self.ch1.apply_button(),
            ChannelId::Ch2 => self.ch2.apply_button(),
        }
    }

    fn apply_rotation(&mut self, channel: ChannelId, dir: i8) {
        match channel {
            ChannelId::Ch1 => self.ch1.apply_rotation(dir),
            ChannelId::Ch2 => self.ch2.apply_rotation(dir),
        }
    }
}

impl Default for SignalGeneratorApp {
    fn default() -> Self {
        Self {
            ch1: ChannelState::default(),
            ch2: ChannelState {
                frequency: 220,
                ..ChannelState::default()
            },
        }
    }
}
