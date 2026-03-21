#![no_std]
#![no_main]
#![deny(
    clippy::mem_forget,
    reason = "mem::forget is generally not safe to do with esp_hal types, especially those \
    holding buffers for the duration of a data transfer."
)]
#![deny(clippy::large_stack_frames)]

use esp_backtrace as _;
use esp_hal::clock::CpuClock;
use esp_hal::dma_circular_buffers;
use esp_hal::i2c::master::{Config as I2cConfig, I2c};
use esp_hal::i2s::master::{Channels, Config, DataFormat, I2s};
use esp_hal::main;
use esp_hal::time::{Duration, Instant, Rate};

use siggen::audio::{self, DdsState, fill_stereo_buffer};
use siggen::encoder;
use siggen::encoder::{ChannelId, EncoderEvent};
use siggen::oled::OledDisplay;
use siggen::ui::{ChannelState, SignalGeneratorApp, Waveform};

extern crate alloc;

// This creates a default app-descriptor required by the esp-idf bootloader.
// For more information see: <https://docs.espressif.com/projects/esp-idf/en/stable/esp32/api-reference/system/app_image_format.html#application-description>
esp_bootloader_esp_idf::esp_app_desc!();

/// Ping-pong DMA buffer: 256 stereo frames per half × 4 bytes/frame (`Data16Channel16`) = 1024 B.
const DMA_BUF_BYTES: usize = 1024;

// For fixed sine on both channels (ignore encoders), set `FORCE_SINE_TEST` in `audio.rs`.

#[allow(
    clippy::large_stack_frames,
    reason = "it's not unusual to allocate larger buffers etc. in main"
)]
#[main]
fn main() -> ! {
    // generator version: 1.2.0

    esp_println::logger::init_logger_from_env();

    let config = esp_hal::Config::default().with_cpu_clock(CpuClock::max());
    let peripherals = esp_hal::init(config);

    let esp_hal::peripherals::Peripherals {
        IO_MUX,
        I2C0,
        I2S0,
        DMA_CH0,
        GPIO0,
        GPIO1,
        GPIO2,
        GPIO3,
        GPIO4,
        GPIO5,
        GPIO6,
        GPIO7,
        GPIO8,
        GPIO9,
        GPIO10,
        ..
    } = peripherals;

    esp_alloc::heap_allocator!(#[esp_hal::ram(reclaimed)] size: 66320);

    let mut app = SignalGeneratorApp::default();
    let mut display_focus = ChannelId::Ch1;
    let mut dds_ch1 = DdsState::default();
    let mut dds_ch2 = DdsState::default();

    // OLED: SSD1306 on internal I2C (0x3C by default).
    let i2c_cfg = I2cConfig::default().with_frequency(Rate::from_khz(400));
    let i2c = I2c::new(I2C0, i2c_cfg)
        .unwrap()
        .with_sda(GPIO5)
        .with_scl(GPIO6);
    let mut oled = OledDisplay::new(i2c);
    oled.render(&app, display_focus);

    // I2S TX for PCM5102 DAC: BCK=GPIO3, LCK=GPIO4, DIN=GPIO7
    // Ping-pong: two halves of 1024 bytes each
    let (_, _, tx_buffer, tx_descriptors) = dma_circular_buffers!(DMA_BUF_BYTES * 2);

    // Philips I2S timing for stereo: esp-hal exposes this as `new_tdm_philips()`.
    // 48 kHz + `Data16Channel16`: 64×Fs frame at 16-bit stereo for cleaner ESP32-C3 clock dividers
    // (less BCK/LR jitter → happier PCM5102A internal PLL than bad 44.1 k / 32-bit slot combos).
    let i2s_config = Config::new_tdm_philips()
        .with_sample_rate(Rate::from_hz(48_000))
        .with_data_format(DataFormat::Data16Channel16)
        .with_channels(Channels::STEREO);

    let i2s = I2s::new(I2S0, DMA_CH0, i2s_config).unwrap();
    let mut i2s_tx = i2s
        .i2s_tx
        .with_bclk(GPIO3)
        .with_ws(GPIO4)
        .with_dout(GPIO7)
        .build(tx_descriptors);

    // Startup beep: 440 Hz sine on both channels for ~150 ms
    let beep_app = SignalGeneratorApp {
        ch1: ChannelState {
            frequency: 440,
            waveform: Waveform::Sine,
            ..ChannelState::default()
        },
        ch2: ChannelState {
            frequency: 440,
            waveform: Waveform::Sine,
            ..ChannelState::default()
        },
    };
    let mut beep_dds1 = DdsState::default();
    let mut beep_dds2 = DdsState::default();
    fill_stereo_buffer(
        tx_buffer.as_mut(),
        &beep_app,
        &mut beep_dds1,
        &mut beep_dds2,
    );
    let mut transfer = i2s_tx.write_dma_circular(&*tx_buffer).unwrap();

    let beep_duration = Duration::from_millis(150);
    let beep_start = Instant::now();
    while beep_start.elapsed() < beep_duration {
        if let Ok(avail) = transfer.available() {
            let align = audio::STEREO_FRAME_BYTES;
            if avail >= align {
                let to_push = (avail / align) * align;
                let _ = transfer.push_with(|buf| {
                    let len = to_push.min(buf.len());
                    fill_stereo_buffer(&mut buf[..len], &beep_app, &mut beep_dds1, &mut beep_dds2);
                    len
                });
            }
        }
    }

    // KY-040 encoder GPIO interrupts
    let mut io = esp_hal::gpio::Io::new(IO_MUX);
    encoder::init_gpio_interrupts(&mut io, GPIO0, GPIO1, GPIO2, GPIO8, GPIO9, GPIO10);

    let btn_debounce = Duration::from_millis(300);
    let rotate_debounce = Duration::from_millis(50);
    let mut last_btn1 = Instant::now() - btn_debounce;
    let mut last_btn2 = Instant::now() - btn_debounce;
    let mut last_rotate_ch1 = Instant::now() - rotate_debounce;
    let mut last_rotate_ch2 = Instant::now() - rotate_debounce;

    loop {
        // Feed DMA buffer when space available (ping-pong)
        if let Ok(avail) = transfer.available() {
            let align = audio::STEREO_FRAME_BYTES;
            if avail >= align {
                let to_push = (avail / align) * align;
                let _ = transfer.push_with(|buf| {
                    let len = to_push.min(buf.len());
                    fill_stereo_buffer(&mut buf[..len], &app, &mut dds_ch1, &mut dds_ch2);
                    len
                });
            }
        }

        if let Some(event) = encoder::pop_event() {
            match event {
                EncoderEvent::Button { channel } => {
                    let ok = match channel {
                        ChannelId::Ch1 => last_btn1.elapsed() >= btn_debounce,
                        ChannelId::Ch2 => last_btn2.elapsed() >= btn_debounce,
                    };

                    if ok {
                        app.handle_event(event);
                        display_focus = channel;
                        match channel {
                            ChannelId::Ch1 => last_btn1 = Instant::now(),
                            ChannelId::Ch2 => last_btn2 = Instant::now(),
                        }
                        oled.render(&app, display_focus);
                    }
                }
                EncoderEvent::Rotate { channel, dir } => {
                    let ok = match channel {
                        ChannelId::Ch1 => last_rotate_ch1.elapsed() >= rotate_debounce,
                        ChannelId::Ch2 => last_rotate_ch2.elapsed() >= rotate_debounce,
                    };
                    if ok {
                        match channel {
                            ChannelId::Ch1 => last_rotate_ch1 = Instant::now(),
                            ChannelId::Ch2 => last_rotate_ch2 = Instant::now(),
                        }
                        app.handle_event(EncoderEvent::Rotate { channel, dir });
                        display_focus = channel;
                        oled.render(&app, display_focus);
                    }
                }
            }
        }
    }
}
