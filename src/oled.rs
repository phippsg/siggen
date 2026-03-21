use crate::ui::{MenuState, SignalGeneratorApp, Waveform};
use embedded_graphics::{
    mono_font::MonoTextStyle,
    mono_font::ascii::FONT_6X10,
    pixelcolor::BinaryColor,
    prelude::*,
    text::{Baseline, Text},
};
use heapless::String;
use ssd1306::{
    I2CDisplayInterface, Ssd1306,
    mode::BufferedGraphicsMode,
    mode::DisplayConfig,
    prelude::{DisplayRotation, DisplaySize72x40, I2CInterface},
};

/// FONT_6X10: 6 px per character width, 10 px height.
/// 72x40 display: 12 chars per line, 4 lines.
const LINE_H: i32 = 10;

type Display<I2C> =
    Ssd1306<I2CInterface<I2C>, DisplaySize72x40, BufferedGraphicsMode<DisplaySize72x40>>;

pub struct OledDisplay<I2C> {
    display: Display<I2C>,
}

impl<I2C> OledDisplay<I2C>
where
    I2C: embedded_hal::i2c::I2c,
{
    pub fn new(i2c: I2C) -> Self {
        let interface = I2CDisplayInterface::new(i2c);
        let display = Ssd1306::new(interface, DisplaySize72x40, DisplayRotation::Rotate0)
            .into_buffered_graphics_mode();

        let mut this = Self { display };
        this.display.init().unwrap();
        this
    }

    /// Renders the focused channel full-screen with a larger font.
    /// `focus_channel` determines which channel is shown.
    pub fn render(&mut self, app: &SignalGeneratorApp, focus_channel: crate::encoder::ChannelId) {
        self.display.clear_buffer();

        let ch = match focus_channel {
            crate::encoder::ChannelId::Ch1 => &app.ch1,
            crate::encoder::ChannelId::Ch2 => &app.ch2,
        };
        let label = match focus_channel {
            crate::encoder::ChannelId::Ch1 => "CH1",
            crate::encoder::ChannelId::Ch2 => "CH2",
        };

        self.draw_channel_fullscreen(label, ch);
        self.display.flush().unwrap();
    }

    fn draw_channel_fullscreen(&mut self, label: &str, ch: &crate::ui::ChannelState) {
        let style = MonoTextStyle::new(&FONT_6X10, BinaryColor::On);
        use core::fmt::Write;

        if ch.waveform == Waveform::None {
            let mut line: String<16> = String::new();
            let _ = write!(line, "{} OFF", label);
            Text::with_baseline(&line, Point::new(0, 0), style, Baseline::Top)
                .draw(&mut self.display)
                .ok();
            return;
        }

        let waveform_code = waveform_code(ch.waveform);
        let step_value = crate::ui::ChannelState::STEP_VALUES[ch.step_index];

        // Row 1: channel label
        let mut line: String<16> = String::new();
        let _ = write!(line, "{}", label);
        Text::with_baseline(&line, Point::new(0, 0), style, Baseline::Top)
            .draw(&mut self.display)
            .ok();

        // Row 2: frequency (with > when selected). Max 12 chars at 6px.
        line.clear();
        let prefix = if ch.menu == MenuState::TuneFrequency {
            ">Freq:"
        } else {
            " Freq:"
        };
        let _ = write!(line, "{} {}", prefix, ch.frequency);
        Text::with_baseline(&line, Point::new(0, LINE_H), style, Baseline::Top)
            .draw(&mut self.display)
            .ok();

        // Row 3: waveform
        line.clear();
        let prefix = if ch.menu == MenuState::SelectWaveform {
            ">"
        } else {
            " "
        };
        let _ = write!(line, "{}Wave: {}", prefix, waveform_code);
        Text::with_baseline(&line, Point::new(0, LINE_H * 2), style, Baseline::Top)
            .draw(&mut self.display)
            .ok();

        // Row 4: step (max 12 chars; "> Stp: 10000" = 12)
        line.clear();
        let prefix = if ch.menu == MenuState::SelectStep {
            ">"
        } else {
            " "
        };
        let _ = write!(line, "{}Stp: {}", prefix, step_value);
        Text::with_baseline(&line, Point::new(0, LINE_H * 3), style, Baseline::Top)
            .draw(&mut self.display)
            .ok();
    }
}

fn waveform_code(w: Waveform) -> &'static str {
    match w {
        Waveform::None => "OFF",
        Waveform::Sine => "Sine",
        Waveform::Square => "Sqr",
        Waveform::Triangle => "Tri",
    }
}
