//! Direct Digital Synthesis (DDS) audio generation.
//!
//! Integer-only, no floating-point. Uses a pre-calculated sine LUT and
//! phase accumulator. Output feeds ping-pong DMA buffers as (Left, Right)
//! from Ch1 and Ch2.

include!(concat!(env!("OUT_DIR"), "/sine_lut.rs"));

use crate::ui::{ChannelState, SignalGeneratorApp, Waveform};

/// Sample rate in Hz. Must match I2S configuration.
pub const SAMPLE_RATE: u32 = 44100;

/// Phase accumulator width. 32 bits gives ~0.1 Hz resolution at 44.1 kHz.
const PHASE_BITS: u32 = 32;

/// Amplitude scale: output samples are in range [-32767, 32767].
const AMPLITUDE: i32 = 32767;

/// DDS state per channel: phase accumulator.
#[derive(Clone, Copy)]
pub struct DdsState {
    pub phase: u32,
}

impl Default for DdsState {
    fn default() -> Self {
        Self { phase: 0 }
    }
}

impl DdsState {
    /// Phase increment per sample for given frequency.
    /// `incr = (freq << PHASE_BITS) / SAMPLE_RATE`
    #[inline]
    pub fn phase_increment(freq: u32) -> u32 {
        ((freq as u64) << PHASE_BITS) as u32 / SAMPLE_RATE
    }

    /// Advance phase and return next sample for the given channel state.
    /// Returns 0 for Waveform::None.
    #[inline]
    pub fn next_sample(&mut self, ch: &ChannelState, incr: u32) -> i16 {
        let sample = match ch.waveform {
            Waveform::None => 0i16,
            Waveform::Sine => self.sine_sample(),
            Waveform::Square => self.square_sample(),
            Waveform::Triangle => self.triangle_sample(),
        };
        self.phase = self.phase.wrapping_add(incr);
        sample
    }

    #[inline]
    fn sine_sample(&self) -> i16 {
        // 1024-entry LUT: use top 10 bits of 32-bit phase
        let idx = (self.phase >> 22) as usize;
        SINE_LUT[idx]
    }

    #[inline]
    fn square_sample(&self) -> i16 {
        if (self.phase & 0x8000_0000) != 0 {
            AMPLITUDE as i16
        } else {
            -(AMPLITUDE as i16)
        }
    }

    #[inline]
    fn triangle_sample(&self) -> i16 {
        let t = (self.phase >> 16) as u16;
        let x = if (t & 0x8000) != 0 {
            0xFFFF - t
        } else {
            t
        };
        let y = (x as i32) * 2 - 0x7FFF;
        (y.clamp(-AMPLITUDE, AMPLITUDE)) as i16
    }
}

/// Fill a stereo buffer (interleaved L,R) from app state.
/// Buffer layout: L0, R0, L1, R1, ... (i16 little-endian = 4 bytes per frame).
pub fn fill_stereo_buffer(
    buf: &mut [u8],
    app: &SignalGeneratorApp,
    dds_ch1: &mut DdsState,
    dds_ch2: &mut DdsState,
) {
    let incr_ch1 = DdsState::phase_increment(app.ch1.frequency);
    let incr_ch2 = DdsState::phase_increment(app.ch2.frequency);

    let frames = buf.len() / 4;
    for i in 0..frames {
        let l = dds_ch1.next_sample(&app.ch1, incr_ch1);
        let r = dds_ch2.next_sample(&app.ch2, incr_ch2);

        let off = i * 4;
        buf[off..off + 2].copy_from_slice(&l.to_le_bytes());
        buf[off + 2..off + 4].copy_from_slice(&r.to_le_bytes());
    }
}
