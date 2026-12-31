//! The stack of the main thread: 8 MB on Windows and in the browser as on Linux and macOS. Both have 1 MB by default,
//! which the start of the editor needs nearly alone; on Windows the overflow ended it without a window or a message.

const STACK: usize = 8 << 20;

fn main() {
    println!("cargo::rerun-if-changed=build.rs");
    let target = |key: &str| std::env::var(format!("CARGO_CFG_TARGET_{key}")).unwrap_or_default();
    match (target("ARCH").as_str(), target("OS").as_str(), target("ENV").as_str()) {
        ("wasm32", ..) => println!("cargo::rustc-link-arg=-zstack-size={STACK}"),
        (_, "windows", "msvc") => println!("cargo::rustc-link-arg=/STACK:{STACK}"),
        (_, "windows", _) => println!("cargo::rustc-link-arg=-Wl,--stack,{STACK}"),
        _ => {}
    }
}
