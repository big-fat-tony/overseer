fn main() {
    // libobs (DLLs, data, plugins) and extprocess_recorder.exe, which the recorder runs:
    // - into target/<profile>/libobs, beside overseer.exe, for running the built exe directly
    // - into target/libobs, which tauri.conf.json bundles into the installer
    build_helper::Builder::new()
        .build()
        .expect("failed to copy libobs next to overseer.exe");
    build_helper::Builder::new()
        .with_path("./target/")
        .build()
        .expect("failed to copy libobs for bundling");
    tauri_build::build()
}
