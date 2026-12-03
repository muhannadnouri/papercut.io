# Offline Translation

Desktop document translation updated on 2026-12-03. The [experiment history](offline-translation-experiment-history.md) records the model comparisons and release decisions.

## Save an English document with Hy-MT3

Run `npm run desktop` on `feature/offline-translation` and launch the built app.
In **Translation → Translation Setup**, install **Hy-MT3 7B Q4_K_M** (5.15 GB).
Open a Spanish or French HTML article or EPUB in the Library. Choose **Translate
document** in the reader toolbar, choose the source language, then
start translation. Open the saved English copy under **Translated Documents**.

Hy-MT3 is the only model offered for new desktop translations. During translation
the progress panel names the selected Vulkan GPU or CPU. Removing the model in
**Translation Setup** frees its storage. Saved English documents remain readable
in the Library.

During download, the byte counter shows the amount received and the total size.
The setup dialog can be closed while the download continues. Papercut verifies
the model before announcing installation. During translation, the job card
shows the document title, progress, device and Cancel action. Cancelling during
generation discards the unfinished draft. The source stays available for a retry.

Expand **Latest Translated Passage** during a job to read the most recently
finished passage. It appears after the first passage and updates in place.
Bold and italic spans come from the paragraph prepared for the saved reader.
If Papercut keeps the original, the preview labels its language. Long previews
end with an ellipsis. The full text stays in the document. The preview travels
in the progress event and disappears when the job ends. The only document
write is the normal final save.

Papercut loads the weights once per job. Each passage gets its own inference
context. The saved copy reconstructs validated inline markers with source-owned
links and formatting. Unsupported passages and drafts that fail the marker checks
keep their source text and formatting under a visible language label. Completion
reports how many passages were retained, including zero. The count measures
fallbacks, not translation accuracy. A model or storage failure stops the job.

On the Core Ultra 5 325, the packaged reader saved and reopened a Spanish HTML
article with **cat** bold in English and *clave* italic in the marked original.
A French EPUB kept *without cutting the thread* italic in English and **clef**
bold in the marked original. Each completion reported one retained passage.
A plain Spanish control reopened in English with zero retained passages. An
entirely protected French document also saved, with its single original labeled
and its italic text intact. These examples exercised the ordinary Translation tab with the pinned weights
already installed and the paragraph-preview environment variable unset.

### Replay after simplifying desktop translation

On the Core Ultra 5 325, the packaged reader translated the same Spanish HTML
and French EPUB before and after the provider cleanup. All 14 reader blocks
matched in English text, HTML attributes and tag nesting. The Spanish document
kept one protected passage in the original. The French chapter kept all five
bold and five italic spans, with zero fallbacks.

The completion panel showed **Intel(R) Graphics (PTL) (Vulkan GPU)**. Running
the Spanish control with only software Vulkan exposed selected **Intel(R)
Core(TM) Ultra 5 325 (CPU)**. Identical output establishes regression parity
for these documents. For example, both packages still translated the contrastive
French *elle* referring to a clock as *she*.

In a packaged two-paragraph Spanish HTML test on the Intel Vulkan device,
Cancel during generation of the second passage reached the cancelled state in
0.74 seconds (4.08 seconds in the preceding build). The source file matched
byte for byte, and no partial translation appeared on disk or in the Library.
Retrying saved one English document. These timings describe one run per build.

The packaged passage preview showed bold **cat** in an English draft from
Spanish HTML and italic *clave* in a retained Spanish passage. A French EPUB
showed bold **clef** with its French fallback label. Its accepted English draft
rendered “The *chat* is sleeping in the house.” The emphasis survived, but the
model left the French word for cat in English. A formatting check can accept
a paragraph containing a lexical error.

## Intel GPU and translation throughput

The Vulkan startup list identifies available devices. The job card identifies
the device Papercut selected when it loaded the model. On supported Intel
graphics, Papercut explicitly selects the physical Vulkan device and requests
all model layers for offload. The CPU still verifies the model file at the
start of each job, prepares prompts, samples tokens and coordinates decoding.

On this machine a packaged Spanish HTML translation advanced the app process's
Intel Xe compute counter by 144,705,827 cycles over 201,951,363 elapsed engine
cycles during a 10.52-second inference interval (71.7%). CPU use for that
process averaged 0.38 of one core during the same interval. On the same input,
CPU fallback recorded zero Intel compute cycles, averaged 5.11 CPU cores and
spent 25.63 seconds in translation. Including startup and saving, completion
took 29.91 seconds on Vulkan and 37.95 seconds on CPU. Both jobs translated
both passages. These timings are one observation per device, GPU first. To check another run under Linux, watch the Intel
compute engine during **Translating**. For process attribution, take two samples
of the same DRM client in the app PID's `/proc/<pid>/fdinfo/`, then compare the
changes in `drm-cycles-ccs` and `drm-total-cycles-ccs`. A 3D/render graph
can stay low during compute work. [Linux Xe counter definitions](https://docs.kernel.org/gpu/xe/xe-drm-usage-stats.html)

The desktop build uses up to six CPU inference threads and translates one
passage at a time. On this Core Ultra 5 325, a CPU-only sweep with one, four,
six and eight threads generated 3.23, 8.82, 9.69 and 9.04 tokens/s. A separate
llama.cpp benchmark shared a resident 7B model across two concurrent Vulkan
requests. On a short Spanish/French pair, aggregate generation rose from 11.63
to 14.27 tokens/s, while median individual latency rose from 3.39 to 5.53 s.
The benchmark used greedy decoding with shorter contexts. Before enabling
batching in the reader, compare full chapters under the shipping settings for
elapsed time, peak memory, emphasis, retained counts and cancellation. Keep
previews and final assembly in reading order if passages finish out of order.

## Mobile feasibility

The Android and iOS shipping builds do not include the native Hy-MT3 engine.
A mobile pilot can reuse the desktop passage validation, source fallback and
saved-document path. Cross-compile the pinned llama.cpp runtime for arm64,
then compare a CPU baseline with Metal on iOS and a supported GPU backend on
Android. The 7B GGUF is a 5.15 GB optional download and inference needs
additional memory for the context, buffers and reader. Measure peak memory,
time per chapter after warm-up, and behavior on interruption on real phones.
Replay the same graded Spanish and French fixtures on each backend before
enabling it. Treat 1.8B as a separate quality candidate for smaller phones.
See the upstream [Android build guide](https://github.com/ggml-org/llama.cpp/blob/master/docs/android.md),
[Adreno GPU support matrix](https://github.com/ggml-org/llama.cpp/blob/master/docs/backend/OPENCL.md)
and [Apple XCFramework guide](https://github.com/ggml-org/llama.cpp/blob/master/docs/xcframework.md).
