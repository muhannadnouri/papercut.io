#[cfg(all(not(mobile), feature = "native-translation-llama"))]
use llama_cpp_2::llama_backend::LlamaBackend;
#[cfg(all(not(mobile), feature = "native-translation-llama"))]
use llama_cpp_2::{list_llama_ggml_backend_devices, LlamaBackendDevice, LlamaBackendDeviceType};

/// Prefer the physical Vulkan GPU with the most reported memory. Software Vulkan
/// implementations can enumerate successfully while executing entirely on the CPU.
#[cfg(all(not(mobile), feature = "native-translation-llama"))]
pub(super) fn preferred_vulkan_device(backend: &LlamaBackend) -> Option<LlamaBackendDevice> {
    if !backend.supports_gpu_offload() {
        return None;
    }
    list_llama_ggml_backend_devices()
        .into_iter()
        .filter(|device| {
            device.backend.eq_ignore_ascii_case("vulkan")
                && matches!(
                    device.device_type,
                    LlamaBackendDeviceType::Gpu | LlamaBackendDeviceType::IntegratedGpu
                )
        })
        .max_by_key(|device| device.memory_total)
}
