// Some Android drivers return success and silently produce zeros. Exercise both
// quantized weight formats used by the shipped GGUF before trusting model output.
#include "ggml-alloc.h"
#include "ggml-backend.h"
#include <algorithm>
#include <cmath>
#include <memory>
#include <vector>

static bool product_matches(ggml_backend_dev_t device, ggml_backend_t backend, ggml_type type) {
    std::unique_ptr<ggml_context, decltype(&ggml_free)> ctx(
        ggml_init({2 * 1024 * 1024, nullptr, true}), ggml_free);
    if (!ctx) return false;
    auto weights = ggml_new_tensor_2d(ctx.get(), type, 256, 256);
    auto input = ggml_new_tensor_2d(ctx.get(), GGML_TYPE_F32, 256, 4);
    auto output = ggml_mul_mat(ctx.get(), weights, input);
    if (!ggml_backend_dev_supports_op(device, output)) return false;

    auto graph = ggml_new_graph(ctx.get());
    ggml_build_forward_expand(graph, output);
    std::unique_ptr<ggml_backend_buffer, decltype(&ggml_backend_buffer_free)> buffer(
        ggml_backend_alloc_ctx_tensors(ctx.get(), backend), ggml_backend_buffer_free);
    if (!buffer) return false;
    std::vector<float> ones(256 * 256, 1.0f);
    if (type == GGML_TYPE_F32) {
        ggml_backend_tensor_set(weights, ones.data(), 0, ggml_nbytes(weights));
    } else {
        std::vector<unsigned char> packed(ggml_nbytes(weights));
        ggml_quantize_chunk(type, ones.data(), packed.data(), 0, 256, 256, nullptr);
        ggml_backend_tensor_set(weights, packed.data(), 0, packed.size());
    }
    ggml_backend_tensor_set(input, ones.data(), 0, ggml_nbytes(input));
    // Initialize the destination so a skipped dispatch cannot pass on stale data.
    std::vector<float> result(ggml_nelements(output), 0.0f);
    ggml_backend_tensor_set(output, result.data(), 0, ggml_nbytes(output));
    if (ggml_backend_graph_compute(backend, graph) != GGML_STATUS_SUCCESS) return false;
    ggml_backend_tensor_get(output, result.data(), 0, ggml_nbytes(output));
    return std::all_of(result.begin(), result.end(), [](float x) { return std::abs(x - 256.f) < 1.f; });
}

// Catch driver exceptions on the C++ side of the Rust boundary.
extern "C" bool papercut_gpu_correct(size_t index) noexcept {
    try {
        if (index >= ggml_backend_dev_count()) return false;
        auto device = ggml_backend_dev_get(index);
        std::unique_ptr<ggml_backend, decltype(&ggml_backend_free)> backend(
            ggml_backend_dev_init(device, nullptr), ggml_backend_free);
        if (!backend) return false;
        for (auto type : {GGML_TYPE_F32, GGML_TYPE_Q4_K, GGML_TYPE_Q6_K}) {
            if (!product_matches(device, backend.get(), type)) return false;
        }
        return true;
    } catch (...) {
        return false;
    }
}
