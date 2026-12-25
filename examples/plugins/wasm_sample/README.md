# WASM sample

A WASM plugin with a check, a report and a command ([docs/plugins.md](../../../docs/plugins.md#wasm-plugins)). Its source is
in `source`. After a change, build the module and copy it here:

```bash
rustup target add wasm32-unknown-unknown
cd source
export RUSTFLAGS="--remap-path-prefix=$HOME/.cargo=cargo"
cargo build --release --target wasm32-unknown-unknown --target-dir ../../../../target/wasm_sample
cp ../../../../target/wasm_sample/wasm32-unknown-unknown/release/wasm_sample.wasm ..
```

`RUSTFLAGS` keeps the path of your home folder, and with it your user name, out of the module (on Windows give the path as
`C:\Users\<name>\.cargo`).
