fn main() {
    // libobs (DLLs, data, plugins) and extprocess_recorder.exe, which the recorder runs:
    // - into target/<profile>/libobs, beside overseer.exe, for running the built exe directly
    // - into target/libobs, which tauri.conf.json bundles into the installer
    #[cfg(windows)]
    {
        build_helper::Builder::new()
            .build()
            .expect("failed to copy libobs next to overseer.exe");
        build_helper::Builder::new()
            .with_path("./target/")
            .build()
            .expect("failed to copy libobs for bundling");
    }
    // recording is Windows-only; tauri.conf.json still bundles target/libobs, so it must exist
    #[cfg(not(windows))]
    std::fs::create_dir_all("target/libobs").expect("failed to create target/libobs");
    tauri_build::build()
}
