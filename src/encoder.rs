#![allow(dead_code)]
#![allow(elided_lifetimes_in_paths)]
// Nested `if` in GPIO ISR: clearer than `if let … &&` for some toolchains / rust-analyzer versions.
#![allow(clippy::collapsible_if)]

use core::cell::RefCell;
use critical_section::Mutex;

use esp_hal::gpio::{Event, Input, InputConfig, InputPin, Io, Pull};
use esp_hal::handler;

/// Which physical encoder produced an event.
#[derive(Copy, Clone, PartialEq, Eq)]
pub enum ChannelId {
    Ch1,
    Ch2,
}

/// High-level input events produced by encoder/button hardware.
///
/// This is intentionally small and "ISR-friendly": interrupts should only
/// publish these events into the mailbox.
#[derive(Copy, Clone, PartialEq, Eq)]
pub enum EncoderEvent {
    Rotate { channel: ChannelId, dir: i8 },
    Button { channel: ChannelId },
}

/// Interrupt-to-main mailbox.
///
/// We intentionally separate rotate and button events so a burst of rotation
/// IRQs can't overwrite a button press (KY-040 contact bounce can generate
/// multiple IRQs close together).
static ROTATE_SLOT: Mutex<RefCell<Option<EncoderEvent>>> = Mutex::new(RefCell::new(None));
static BUTTON_SLOT: Mutex<RefCell<Option<EncoderEvent>>> = Mutex::new(RefCell::new(None));

static CH1_CLK: Mutex<RefCell<Option<Input>>> = Mutex::new(RefCell::new(None));
static CH1_DT: Mutex<RefCell<Option<Input>>> = Mutex::new(RefCell::new(None));
static CH1_SW: Mutex<RefCell<Option<Input>>> = Mutex::new(RefCell::new(None));

static CH2_CLK: Mutex<RefCell<Option<Input>>> = Mutex::new(RefCell::new(None));
static CH2_DT: Mutex<RefCell<Option<Input>>> = Mutex::new(RefCell::new(None));
static CH2_SW: Mutex<RefCell<Option<Input>>> = Mutex::new(RefCell::new(None));

// Latch to ensure "one event per physical press".
// We only emit a Button event on the transition into the active-low state,
// and we ignore further IRQs while the switch remains held low.
static CH1_SW_LATCH_PRESSED: Mutex<RefCell<bool>> = Mutex::new(RefCell::new(false));
static CH2_SW_LATCH_PRESSED: Mutex<RefCell<bool>> = Mutex::new(RefCell::new(false));

#[handler]
fn gpio_irq() {
    critical_section::with(|cs| {
        // Rotary direction decoding (KY-040):
        // On a CLK edge, sample the DT level to decide direction.
        let ch1_dt_high = CH1_DT
            .borrow(cs)
            .borrow()
            .as_ref()
            .map(|dt| dt.is_high())
            .unwrap_or(false);

        let ch2_dt_high = CH2_DT
            .borrow(cs)
            .borrow()
            .as_ref()
            .map(|dt| dt.is_high())
            .unwrap_or(false);

        // Ch1 rotation
        {
            let mut clk = CH1_CLK.borrow(cs).borrow_mut();
            if let Some(clk) = clk.as_mut() {
                if clk.is_interrupt_set() {
                    clk.clear_interrupt();
                    let dir = if ch1_dt_high { 1 } else { -1 };
                    *ROTATE_SLOT.borrow(cs).borrow_mut() = Some(EncoderEvent::Rotate {
                        channel: ChannelId::Ch1,
                        dir,
                    });
                }
            }
        }

        // Ch2 rotation
        {
            let mut clk = CH2_CLK.borrow(cs).borrow_mut();
            if let Some(clk) = clk.as_mut() {
                if clk.is_interrupt_set() {
                    clk.clear_interrupt();
                    let dir = if ch2_dt_high { 1 } else { -1 };
                    *ROTATE_SLOT.borrow(cs).borrow_mut() = Some(EncoderEvent::Rotate {
                        channel: ChannelId::Ch2,
                        dir,
                    });
                }
            }
        }

        // Ch1 button
        {
            let mut sw = CH1_SW.borrow(cs).borrow_mut();
            if let Some(sw) = sw.as_mut() {
                if sw.is_interrupt_set() {
                    sw.clear_interrupt();

                    let is_pressed = sw.is_low();
                    let mut latched = CH1_SW_LATCH_PRESSED.borrow(cs).borrow_mut();

                    if is_pressed {
                        if !*latched {
                            // Require a short stable-low window before accepting press.
                            let mut stable_low = true;
                            for _ in 0..3 {
                                if !sw.is_low() {
                                    stable_low = false;
                                    break;
                                }
                                core::hint::spin_loop();
                            }

                            if stable_low {
                                *latched = true;
                                *BUTTON_SLOT.borrow(cs).borrow_mut() = Some(EncoderEvent::Button {
                                    channel: ChannelId::Ch1,
                                });
                            }
                        }
                    } else {
                        // Clear latch only after a stable released (HIGH) window.
                        if *latched {
                            let mut still_released = true;
                            // Small sampling window to ignore short bounce spikes.
                            for _ in 0..3 {
                                if sw.is_low() {
                                    still_released = false;
                                    break;
                                }
                                core::hint::spin_loop();
                            }
                            if still_released {
                                *latched = false;
                            }
                        }
                    }
                }
            }
        }

        // Ch2 button
        {
            let mut sw = CH2_SW.borrow(cs).borrow_mut();
            if let Some(sw) = sw.as_mut() {
                if sw.is_interrupt_set() {
                    sw.clear_interrupt();

                    let is_pressed = sw.is_low();
                    let mut latched = CH2_SW_LATCH_PRESSED.borrow(cs).borrow_mut();

                    if is_pressed {
                        if !*latched {
                            let mut stable_low = true;
                            for _ in 0..3 {
                                if !sw.is_low() {
                                    stable_low = false;
                                    break;
                                }
                                core::hint::spin_loop();
                            }

                            if stable_low {
                                *latched = true;
                                *BUTTON_SLOT.borrow(cs).borrow_mut() = Some(EncoderEvent::Button {
                                    channel: ChannelId::Ch2,
                                });
                            }
                        }
                    } else {
                        if *latched {
                            let mut still_released = true;
                            for _ in 0..3 {
                                if sw.is_low() {
                                    still_released = false;
                                    break;
                                }
                                core::hint::spin_loop();
                            }
                            if still_released {
                                *latched = false;
                            }
                        }
                    }
                }
            }
        }
    });
}

pub fn init_gpio_interrupts<'d>(
    io: &mut Io<'d>,
    ch1_clk: impl InputPin + 'd + 'static,
    ch1_dt: impl InputPin + 'd + 'static,
    ch1_sw: impl InputPin + 'd + 'static,
    ch2_clk: impl InputPin + 'd + 'static,
    ch2_dt: impl InputPin + 'd + 'static,
    ch2_sw: impl InputPin + 'd + 'static,
) {
    io.set_interrupt_handler(gpio_irq);

    // KY-040 modules use mechanical contacts; enable pull-ups on all lines.
    let config = InputConfig::default().with_pull(Pull::Up);

    let mut ch1_clk_in = Input::new(ch1_clk, config);
    let ch1_dt_in = Input::new(ch1_dt, config);
    let mut ch1_sw_in = Input::new(ch1_sw, config);

    let mut ch2_clk_in = Input::new(ch2_clk, config);
    let ch2_dt_in = Input::new(ch2_dt, config);
    let mut ch2_sw_in = Input::new(ch2_sw, config);

    ch1_clk_in.listen(Event::FallingEdge);
    // SW uses AnyEdge and ISR level checks for press/release latching.
    ch1_sw_in.listen(Event::AnyEdge);

    ch2_clk_in.listen(Event::FallingEdge);
    ch2_sw_in.listen(Event::AnyEdge);

    critical_section::with(|cs| {
        CH1_CLK.borrow_ref_mut(cs).replace(ch1_clk_in);
        CH1_DT.borrow_ref_mut(cs).replace(ch1_dt_in);
        CH1_SW.borrow_ref_mut(cs).replace(ch1_sw_in);

        CH2_CLK.borrow_ref_mut(cs).replace(ch2_clk_in);
        CH2_DT.borrow_ref_mut(cs).replace(ch2_dt_in);
        CH2_SW.borrow_ref_mut(cs).replace(ch2_sw_in);
    });
}

/// Publish an event from interrupt context (or from main).
pub fn push_event(event: EncoderEvent) {
    critical_section::with(|cs| match event {
        EncoderEvent::Rotate { .. } => {
            *ROTATE_SLOT.borrow(cs).borrow_mut() = Some(event);
        }
        EncoderEvent::Button { .. } => {
            *BUTTON_SLOT.borrow(cs).borrow_mut() = Some(event);
        }
    });
}

/// Take (consume) the latest event, returning `None` if the mailbox is empty.
pub fn pop_event() -> Option<EncoderEvent> {
    critical_section::with(|cs| {
        // Prefer button events so menu selection doesn't get lost.
        if BUTTON_SLOT.borrow(cs).borrow().is_some() {
            BUTTON_SLOT.borrow(cs).borrow_mut().take()
        } else {
            ROTATE_SLOT.borrow(cs).borrow_mut().take()
        }
    })
}
