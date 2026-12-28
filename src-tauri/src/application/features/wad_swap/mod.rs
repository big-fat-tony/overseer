mod ddragon;
pub mod feature;
#[cfg(test)]
mod replay_skin;
pub mod service;
pub mod skins;
pub mod swap;

/// Waits until a file is really on the disk, in case the power goes. Tests go without: none can
/// see it, and it is most of what they would wait for.
fn on_disk(file: &std::fs::File) -> std::io::Result<()> {
    if cfg!(test) {
        return Ok(());
    }
    file.sync_all()
}
