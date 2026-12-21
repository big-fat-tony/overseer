//! ONNX Runtime sessions for the live overlay's models: the CUDA execution provider when it
//! loads, else DirectML (any DX12 GPU), else the CPU, always with few CPU threads (the PC has 8,
//! shared with the game, OBS and the app).

use std::path::{Path, PathBuf};
use std::sync::Once;

use anyhow::{anyhow, Context, Result};
#[cfg(any(windows, target_os = "macos"))]
use ort::ep;
use ort::session::{builder::GraphOptimizationLevel, Session};

/// Where a session runs.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Device {
    Cuda,
    DirectMl,
    /// Apple's Core ML (macOS builds only, for scoring on the Mac)
    #[cfg(target_os = "macos")]
    CoreMl,
    Cpu,
}

impl Device {
    /// the word the overlay's header uses (`producer.device`)
    pub fn name(self) -> &'static str {
        match self {
            Device::Cuda => "cuda",
            Device::DirectMl => "directml",
            #[cfg(target_os = "macos")]
            Device::CoreMl => "coreml",
            Device::Cpu => "cpu",
        }
    }
}

/// Which execution providers to try, in order.
#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Deserialize, serde::Serialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum Prefer {
    /// CUDA, then DirectML, then CPU
    #[default]
    Gpu,
    Cuda,
    DirectMl,
    Cpu,
}

/// Puts the CUDA / cuDNN runtime folders on this process's DLL search path once, so the CUDA
/// execution provider finds them (they are not bundled with the app).
pub fn add_dll_dirs(dirs: &[PathBuf]) {
    static ONCE: Once = Once::new();
    ONCE.call_once(|| {
        let mut path: Vec<PathBuf> = dirs.iter().filter(|d| d.is_dir()).cloned().collect();
        if path.is_empty() {
            return;
        }
        if let Some(old) = std::env::var_os("PATH") {
            path.extend(std::env::split_paths(&old));
        }
        if let Ok(joined) = std::env::join_paths(path) {
            // set before any CUDA DLL is loaded; only this process sees it
            unsafe { std::env::set_var("PATH", joined) };
        }
    });
}

/// A session for the model at `path`, on the first provider in `prefer`'s order that loads.
pub fn session(path: &Path, prefer: Prefer, threads: usize) -> Result<(Session, Device)> {
    if !path.is_file() {
        return Err(anyhow!("no model at {}", path.display()));
    }
    let order: &[Device] = match prefer {
        #[cfg(not(target_os = "macos"))]
        Prefer::Gpu => &[Device::Cuda, Device::DirectMl, Device::Cpu],
        #[cfg(target_os = "macos")]
        Prefer::Gpu => &[Device::CoreMl, Device::Cpu],
        Prefer::Cuda => &[Device::Cuda, Device::Cpu],
        Prefer::DirectMl => &[Device::DirectMl, Device::Cpu],
        Prefer::Cpu => &[Device::Cpu],
    };
    let mut last = None;
    for &dev in order {
        match build(path, dev, threads) {
            Ok(s) => return Ok((s, dev)),
            Err(e) => {
                log::info!(
                    "live overlay: {} on {} failed: {e:#}",
                    path.display(),
                    dev.name()
                );
                #[cfg(test)]
                eprintln!("{} on {} failed: {e:#}", path.display(), dev.name());
                last = Some(e);
            }
        }
    }
    Err(last.unwrap_or_else(|| anyhow!("no execution provider")))
}

/// The process's ONNX Runtime environment (made once, kept).
fn environment() -> Result<&'static ort::environment::Environment> {
    static ENV: std::sync::OnceLock<ort::environment::Environment> = std::sync::OnceLock::new();
    if let Some(e) = ENV.get() {
        return Ok(e);
    }
    let env = ort::init()
        .with_name("overseer-live")
        .with_telemetry(false)
        .build()
        .map_err(|e| anyhow!("{e}"))?;
    Ok(ENV.get_or_init(|| env))
}

fn build(path: &Path, dev: Device, threads: usize) -> Result<Session> {
    let mut b = Session::builder(environment()?)
        .map_err(|e| anyhow!("{e}"))?
        .with_optimization_level(GraphOptimizationLevel::Level3)
        .map_err(|e| anyhow!("{e}"))?
        .with_intra_threads(threads.max(1))
        .map_err(|e| anyhow!("{e}"))?
        .with_inter_threads(1)
        .map_err(|e| anyhow!("{e}"))?;
    b = match dev {
        #[cfg(windows)]
        Device::Cuda => b
            .with_execution_providers([ep::CUDA::default().build().error_on_failure()])
            .map_err(|e| anyhow!("{e}"))?,
        #[cfg(windows)]
        Device::DirectMl => b
            // DirectML needs sequential execution and no memory pattern
            .with_memory_pattern(false)
            .map_err(|e| anyhow!("{e}"))?
            .with_parallel_execution(false)
            .map_err(|e| anyhow!("{e}"))?
            .with_execution_providers([ep::DirectML::default().build().error_on_failure()])
            .map_err(|e| anyhow!("{e}"))?,
        // ort's builder turns on automatic device selection (MaxEfficiency), which on macOS
        // always adds Core ML: the CPU device asks for the CPU, Core ML for its MLProgram format
        #[cfg(target_os = "macos")]
        Device::CoreMl => b
            // on the GPU, and only for models with fixed input shapes (symbolic dims split the
            // graph and make Core ML slower than the CPU); other models run on the CPU
            .with_execution_providers([ep::CoreML::default()
                .with_model_format(ep::coreml::ModelFormat::MLProgram)
                .with_compute_units(ep::coreml::ComputeUnits::CPUAndGPU)
                .with_static_input_shapes(true)
                .build()
                .error_on_failure()])
            .map_err(|e| anyhow!("{e}"))?,
        #[cfg(target_os = "macos")]
        Device::Cpu => b
            .with_auto_device(ort::session::builder::AutoDevicePolicy::PreferCPU)
            .map_err(|e| anyhow!("{e}"))?,
        #[cfg(not(windows))]
        Device::Cuda | Device::DirectMl => return Err(anyhow!("{} is Windows only", dev.name())),
        #[cfg(not(target_os = "macos"))]
        Device::Cpu => b,
    };
    b.commit_from_file(path)
        .map_err(|e| anyhow!("{e}"))
        .with_context(|| format!("loading {}", path.display()))
}

/// Runs a single-input, single-output model on an NCHW f32 tensor; returns the output's shape and data.
pub fn run(
    session: &mut Session,
    shape: [usize; 4],
    data: Vec<f32>,
) -> Result<(Vec<i64>, Vec<f32>)> {
    let input = ort::value::Tensor::from_array((shape, data)).map_err(|e| anyhow!("{e}"))?;
    let outputs = session
        .run(ort::inputs![input])
        .map_err(|e| anyhow!("{e}"))?;
    let (shape, data) = outputs[0]
        .try_extract_tensor::<f32>()
        .map_err(|e| anyhow!("{e}"))?;
    Ok((shape.iter().copied().collect(), data.to_vec()))
}
