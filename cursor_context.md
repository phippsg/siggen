# Context: ESP32-C3 Dual-Channel Signal Generator in Rust

## Project Overview
Building a bare-metal, dual-channel signal generator using an ESP32-C3 (RISC-V). The device features two independent rotary encoders for channel control, outputs stereo high-fidelity audio via an external I2S DAC, and displays real-time UI states on a built-in OLED screen.

## Hardware & Wiring
*   **MCU:** ESP32-C3 Development Board (diymore) with built-in 0.42-inch OLED.
*   **Audio Output:** PCM5102A DAC Board (32-bit/384KHz). **Note: SCK pin must be grounded.**
*   **Input:** 2x KY-040 Rotary Encoders (with internal pull-ups enabled in software).

### Pin Mapping Table
| Component | Pin Function | ESP32-C3 GPIO |
| :--- | :--- | :--- |
| **Power** | 3.3V / GND | 3V3 / GND (Shared across all) |
| **Left Knob** | CLK (Rotation) | GPIO 0 |
| **Left Knob** | DT (Direction) | GPIO 1 |
| **Left Knob** | SW (Button) | GPIO 2 |
| **Right Knob** | CLK (Rotation) | GPIO 8 |
| **Right Knob** | DT (Direction) | GPIO 9 |
| **Right Knob** | SW (Button) | GPIO 10 |
| **PCM5102 DAC**| BCK (Bit Clock) | GPIO 3 |
| **PCM5102 DAC**| LCK (Word Select) | GPIO 4 |
| **PCM5102 DAC**| DIN (Data In) | GPIO 7 |
| **OLED** | I2C SDA / SCL | Internal (Usually GPIO 5 / 6) |

## Software Stack
*   **Environment:** Rust `no_std`, `no_main` bare-metal setup.
*   **Target:** `riscv32imc-unknown-none-elf`
*   **Key Crates:**
    *   `esp-hal` (features: `esp32c3`)
    *   `esp-backtrace` (features: `esp32c3`, `panic-handler`, `print-uart`)
    *   `critical-section` (for hardware interrupt state management)
    *   `ssd1306` & `embedded-graphics` (for OLED UI)
    *   `micromath` (for fast `no_std` waveform math)

## Architecture & Data Structures
The UI relies on a Finite State Machine (FSM) managed via hardware interrupts. The main loop is dedicated to updating the OLED and feeding the I2S DMA buffers.

```rust
#[derive(Clone, Copy, PartialEq)]
enum MenuState {
    TuneFrequency,
    SelectWaveform,
    SelectStep,
}

#[derive(Clone, Copy)]
enum Waveform {
    None,   // no output on this channel
    Sine,
    Square,
    Triangle,
}

struct ChannelState {
    state: MenuState,
    waveform: Waveform,
    step_index: usize, // Maps to [1, 10, 100, 1000, 10000]
    frequency: u32,
}

struct SignalGeneratorApp {
    ch1: ChannelState,
    ch2: ChannelState,
}

```

## Block 1 Implementation Notes (Rotary + OLED)

### GPIO events -> UI FSM
* Rotary encoder/button inputs produce `EncoderEvent`s via a mailbox in `src/encoder.rs`.
* The main loop consumes `EncoderEvent`s and applies them in `src/ui.rs` via `SignalGeneratorApp::handle_event()`.
* Button press cycles a per-channel `MenuState`:
  * `TuneFrequency (FQ) -> SelectWaveform (WF) -> SelectStep (ST) -> TuneFrequency (FQ)`
* Rotation edits the parameter currently selected by the channel's `menu` state:
  * `FQ`: rotation changes `frequency` using `STEP_VALUES[step_index]`
  * `WF`: rotation cycles `waveform` (None, Sine, Square, Triangle)
  * `ST`: rotation changes `step_index` (display shows `st{STEP_VALUES[step_index]}`)

### Pin mapping (as currently wired in code)
* Ch1 (left knob): `GPIO0` (CLK), `GPIO1` (DT), `GPIO2` (SW)
* Ch2 (right knob): `GPIO8` (CLK), `GPIO9` (DT), `GPIO10` (SW)

### Electrical input handling assumptions
* Internal pull-ups are enabled for all KY-040 pins in software (`InputConfig::with_pull(Pull::Up)`).
* Switch `SW` is treated as active-low (pressed = reads LOW).
* CLK for rotation uses a falling-edge interrupt.
* SW uses `AnyEdge` interrupts, but we emit only one `Button` event per physical press (see below).

### Button de-bounce / one-press latch
* KY-040 `SW` is mechanical and can generate multiple interrupts during one press/release.
* To prevent “menu cycling too fast” we keep a latch per channel:
  * emit `EncoderEvent::Button` only when transitioning into the active-low pressed state
  * ignore further SW IRQs while SW remains LOW
  * clear the latch on release (with a short stable-high sampling window to reduce bounce)
* CH1 additionally uses a short stable-low sampling window before emitting the press event.

### IRQ mailbox design
* We split rotation and button events into two separate slots (`ROTATE_SLOT`, `BUTTON_SLOT`) to avoid rotation IRQ bursts overwriting a pending button press.
* `pop_event()` prioritizes button events if any are pending.

### OLED rendering (Block 1)
* OLED driver is `ssd1306` + `embedded-graphics` using `DisplaySize72x40`.
* Each channel has its own full-screen view; the displayed channel is the one that last received an event (rotation or button).
* Font is `FONT_6X10` (6×10 px per character) for better readability.
* When `waveform == None`: display shows only `CHx OFF`.
* When waveform is active: shows channel label, Freq, Wave, Step. The selected field is prefixed with `>`.

### Current on-device diagnosis (latest)
* CH2: rock solid (button press cycles menu correctly; rotation only edits the parameter selected by the menu).
* CH1 previously showed unintended extra menu changes, but this was traced to a wiring issue and corrected.
* Current input path is ISR-driven for both channels:
  * `CLK` on falling-edge interrupt for rotation
  * `SW` on `AnyEdge` interrupt with active-low level checks and per-channel one-press latch
  * main loop applies an additional software debounce window for button events

