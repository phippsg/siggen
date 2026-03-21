//! Direct Digital Synthesis (DDS) audio generation.
//!
//! Integer phase accumulator + pre-calculated sine LUT (`build.rs`). The sine path applies an
//! explicit **×32767.0** scale (same as `sin(θ) * 32767.0` before `i16`) so the DAC never sees
//! “unit” amplitudes (−1…1) mistaken for sample codes. Output is interleaved stereo `i16` for
//! `Data16Channel16` I2S (Ch1 = L, Ch2 = R).

include!(concat!(env!("OUT_DIR"), "/sine_lut.rs"));

use crate::ui::{ChannelState, SignalGeneratorApp, Waveform};

/// Sample rate in Hz. Must match I2S configuration.
pub const SAMPLE_RATE: u32 = 48_000;

/// Set to `true` to ignore UI waveform/frequency and drive **sine on both channels** at
/// [`FORCE_SINE_TEST_FREQ_HZ`] (scope / DAC bring-up). Set back to `false` for normal operation.
pub const FORCE_SINE_TEST: bool = true;

/// Frequency used for both channels when [`FORCE_SINE_TEST`] is `true`.
pub const FORCE_SINE_TEST_FREQ_HZ: u32 = 1_000;

/// Phase accumulator width. 32 bits gives fine frequency resolution at 48 kHz.
const PHASE_BITS: u32 = 32;

/// Full-scale peak for 16-bit PCM: `sin(θ) * 32767.0` before `i16` (same as [`DAC_PEAK_F`]).
const AMPLITUDE: i32 = 32767;

/// Explicit DAC peak matching `sin(θ) * 32767.0` — must match sine LUT generation in `build.rs`.
const DAC_PEAK_F: f32 = 32767.0;

/// DDS state per channel: phase accumulator.
#[derive(Clone, Copy, Default)]
pub struct DdsState {
    pub phase: u32,
}

impl DdsState {
    /// Phase increment per sample for given frequency.
    /// `incr = ((freq << PHASE_BITS) / SAMPLE_RATE)` — divide in `u64` before narrowing to `u32`
    /// so the high bits of `(freq << 32)` are not truncated before the division.
    #[inline]
    pub fn phase_increment(freq: u32) -> u32 {
        (((freq as u64) << PHASE_BITS) / (SAMPLE_RATE as u64)) as u32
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
        // 1024-entry LUT: use top 10 bits of 32-bit phase. LUT entries are
        // `round(sin(θ) * 32767.0)` from `build.rs`; re-apply ×32767.0 so the contract is visible
        // (avoids “unit sine” (−1…1) accidentally cast to tiny `i16` codes = silence).
        let idx = (self.phase >> 22) as usize;
        let sin_unit = (SINE_LUT[idx] as f32) / DAC_PEAK_F;
        (sin_unit * DAC_PEAK_F) as i16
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
        let x = if (t & 0x8000) != 0 { 0xFFFF - t } else { t };
        let y = (x as i32) * 2 - 0x7FFF;
        (y.clamp(-AMPLITUDE, AMPLITUDE)) as i16
    }
}

/// Stereo frame size for I2S TX: two little-endian `i16` samples (`Data16Channel16`).
pub const STEREO_FRAME_BYTES: usize = 4;

/// Fill a stereo buffer from app state for I2S master TX + PCM5102-class DACs.
///
/// Packs **L, R** as raw `i16` little-endian (`Data16Channel16`): Ch1 → left, Ch2 → right.
/// If your wiring needs R-first framing, swap the two `copy_from_slice` lines.
pub fn fill_stereo_buffer(
    buf: &mut [u8],
    app: &SignalGeneratorApp,
    dds_ch1: &mut DdsState,
    dds_ch2: &mut DdsState,
) {
    let test_ch = FORCE_SINE_TEST.then(|| ChannelState {
        waveform: Waveform::Sine,
        frequency: FORCE_SINE_TEST_FREQ_HZ,
        ..ChannelState::default()
    });
    let ch1 = test_ch.as_ref().map_or(&app.ch1, |c| c);
    let ch2 = test_ch.as_ref().map_or(&app.ch2, |c| c);

    let incr_ch1 = DdsState::phase_increment(ch1.frequency);
    let incr_ch2 = DdsState::phase_increment(ch2.frequency);

    let frames = buf.len() / STEREO_FRAME_BYTES;
    for i in 0..frames {
        let l = dds_ch1.next_sample(ch1, incr_ch1);
        let r = dds_ch2.next_sample(ch2, incr_ch2);

        let off = i * STEREO_FRAME_BYTES;
        buf[off..off + 2].copy_from_slice(&l.to_le_bytes());
        buf[off + 2..off + 4].copy_from_slice(&r.to_le_bytes());
    }
}
