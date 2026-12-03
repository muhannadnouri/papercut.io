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
