# Building siggen (ESP32-C3)

## If `cargo` fails in Cursor (`unknown proxy name: 'Cursor-…'`)

Your normal `cargo` is `~/.cargo/bin/cargo` → **rustup**. Under **Cursor’s AppImage**, rustup can break.

**Use any of these** (they bypass the rustup shim):

```sh
./cargo build --release
./scripts/esp-cargo build --release
./build-esp.sh --build
```

**After pulling this repo:** open a **new** integrated terminal (or reload the window) so `.vscode/settings.json` prepends `scripts/` to `PATH`. Then plain **`cargo build`** should work in that terminal.

**`.vscode/settings.json` is tracked** in this repo (not ignored) so everyone gets the PATH fix.

## Targets

```sh
rustup target add riscv32imc-unknown-none-elf
```

(Expected by `rust-toolchain.toml`.)

## Other hosts

`scripts/esp-cargo`, `scripts/cargo`, `scripts/rustfmt`, and `scripts/rustc` pick the stable toolchain using `uname`. If that fails, set:

```sh
export ESP_CARGO_HOST=x86_64-unknown-linux-gnu   # example
```
