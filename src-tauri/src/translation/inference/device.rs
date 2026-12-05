use crate::translation::types::TranslationHardware;

#[cfg(not(feature = "native-translation-llama"))]
pub(in crate::translation) fn hardware() -> Result<TranslationHardware, String> {
    Ok(TranslationHardware::default())
}

#[cfg(feature = "native-translation-llama")]
use llama_cpp_2::llama_backend::LlamaBackend;
#[cfg(feature = "native-translation-llama")]
use llama_cpp_2::{list_llama_ggml_backend_devices, LlamaBackendDevice, LlamaBackendDeviceType};

#[cfg(feature = "native-translation-llama")]
pub(super) const GPU_BACKEND: &str = if cfg!(feature = "native-translation-cuda") {
    "CUDA"
} else if cfg!(all(
    any(target_os = "macos", target_os = "ios"),
    target_arch = "aarch64"
)) {
    "Metal"
} else {
    "Vulkan"
};

/// Prefer the physical GPU with the most reported memory. Software Vulkan
/// implementations can enumerate successfully while executing entirely on the CPU.
#[cfg(feature = "native-translation-llama")]
fn preferred_gpu(backend: &LlamaBackend) -> Option<LlamaBackendDevice> {
    if !backend.supports_gpu_offload() {
        return None;
    }
    // ggml registers the Apple backend as MTL, while the job label uses its public name.
    let registry_name = if GPU_BACKEND == "Metal" {
        "MTL"
    } else {
        GPU_BACKEND
    };
    list_llama_ggml_backend_devices()
        .into_iter()
        .filter(|device| {
            device.backend.eq_ignore_ascii_case(registry_name)
                && matches!(
                    device.device_type,
                    LlamaBackendDeviceType::Gpu | LlamaBackendDeviceType::IntegratedGpu
                )
        })
        .max_by_key(|device| device.memory_total)
}

#[cfg(feature = "native-translation-llama")]
pub(super) struct Runtime {
    pub(super) backend: LlamaBackend,
    gpu: Option<LlamaBackendDevice>,
}

#[cfg(feature = "native-translation-llama")]
impl Runtime {
    // llama.cpp permits a single backend. Probes and model loads share its initialization.
    pub(super) fn get() -> Result<&'static Self, String> {
        static RUNTIME: std::sync::LazyLock<Result<Runtime, String>> =
            std::sync::LazyLock::new(|| {
                let mut backend = LlamaBackend::init().map_err(|err| {
                    format!("Could not initialize the local llama.cpp runtime: {err}")
                })?;
                // Keep layer placement visible on demand for packaged hardware qualification.
                if std::env::var_os("PAPERCUT_TRANSLATION_DEVICE_LOG").as_deref()
                    != Some(std::ffi::OsStr::new("1"))
                {
                    backend.void_logs();
                }
                let gpu = preferred_gpu(&backend);
                #[cfg(all(target_os = "android", feature = "native-translation-vulkan"))]
                let gpu = gpu.filter(|device| {
                    unsafe extern "C" {
                        fn papercut_gpu_correct(index: usize) -> bool;
                    }
                    // The index belongs to this initialized backend. Check once before
                    // reporting the GPU in Setup or placing model layers on it.
                    let passed = unsafe { papercut_gpu_correct(device.index) };
                    if !passed {
                        log::warn!(
                            "GPU arithmetic check failed on {}; using CPU",
                            gpu_name(device)
                        );
                    }
                    passed
                });
                Ok(Runtime { backend, gpu })
            });
        RUNTIME.as_ref().map_err(Clone::clone)
    }

    pub(super) fn selected_gpu(&self, acceleration: bool) -> Option<&LlamaBackendDevice> {
        self.gpu.as_ref().filter(|_| acceleration)
    }
}

#[cfg(feature = "native-translation-llama")]
pub(super) fn gpu_name(device: &LlamaBackendDevice) -> &str {
    if device.description.is_empty() {
        &device.name
    } else {
        &device.description
    }
}

#[cfg(feature = "native-translation-llama")]
pub(super) fn supports_two_passages(device: &LlamaBackendDevice) -> bool {
    cfg!(target_os = "linux") && device.device_type == LlamaBackendDeviceType::IntegratedGpu
}

#[cfg(feature = "native-translation-llama")]
pub(in crate::translation) fn hardware() -> Result<TranslationHardware, String> {
    let gpu = Runtime::get()?.selected_gpu(true);
    Ok(TranslationHardware {
        gpu_name: gpu.map(|device| gpu_name(device).to_owned()),
        supports_two_passages: gpu.is_some_and(supports_two_passages),
    })
}
