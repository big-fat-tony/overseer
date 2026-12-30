//! `cargo run --release -p ovr-build [OUT]`: compiles ovr-web to WebAssembly and writes its JavaScript glue, by default to viewer/web/pkg.
//! The same as `wasm-bindgen --target web`, but its version comes from Cargo.lock and nothing has to be installed.
//! `--count` after OUT: a page that counts the memory in use, to measure with.
use anyhow::{ensure, Context, Result};
use std::path::{Path, PathBuf};
use std::process::Command;

fn main() -> Result<()> {
    let viewer = Path::new(env!("CARGO_MANIFEST_DIR")).ancestors().nth(2).context("no viewer folder")?;
    let out = std::env::args().nth(1).map_or(viewer.join("web/pkg"), PathBuf::from);
    let count: &[&str] = if std::env::args().any(|a| a == "--count") { &["--features", "count"] } else { &[] };
    let cargo = std::env::var("CARGO").unwrap_or("cargo".into());
    let ok = Command::new(cargo).current_dir(viewer).args(["build", "--release", "-p", "ovr-web", "--target", "wasm32-unknown-unknown"]).args(count).status()?.success();
    ensure!(ok, "ovr-web does not build");
    let target = std::env::var_os("CARGO_TARGET_DIR").map_or(viewer.join("target"), PathBuf::from);
    let wasm = target.join("wasm32-unknown-unknown/release/ovr_web.wasm");
    // (the names of its functions are a seventh of it, and nobody reads them there)
    wasm_bindgen_cli_support::Bindgen::new().remove_name_section(true).input_path(&wasm).web(true)?.omit_default_module_path(false).typescript(true).generate(&out)?;
    let size = std::fs::metadata(out.join("ovr_web_bg.wasm"))?.len();
    println!("{}: {} KB of WebAssembly", out.display(), size / 1000);
    Ok(())
}
