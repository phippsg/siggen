//! Generates the sine lookup table for DDS (no floating-point at runtime).

use std::env;
use std::fs::File;
use std::io::Write;
use std::path::Path;

fn main() {
    let out_dir = env::var("OUT_DIR").unwrap();
    let dest_path = Path::new(&out_dir).join("sine_lut.rs");
    let mut f = File::create(&dest_path).unwrap();

    const LUT_SIZE: usize = 1024;
    writeln!(
        f,
        "// Auto-generated sine LUT for DDS. {} entries, i16 amplitude.",
        LUT_SIZE
    )
    .unwrap();
    writeln!(f, "pub const SINE_LUT: [i16; {}] = [", LUT_SIZE).unwrap();

    for i in 0..LUT_SIZE {
        let rad = 2.0 * std::f64::consts::PI * (i as f64) / (LUT_SIZE as f64);
        let val = rad.sin() * 32767.0;
        let rounded = val.round() as i32;
        let clamped = rounded.clamp(-32767, 32767) as i16;
        writeln!(f, "    {},", clamped).unwrap();
    }

    writeln!(f, "];").unwrap();
    println!("cargo:rerun-if-changed=build.rs");
}
