# Maintaining desktop translation

## Follow one job

Start at the [translation module guide](../src-tauri/src/translation/mod.rs).

| Responsibility | Where to look |
| --- | --- |
| Check the requested language pair, source identity and model, then reserve the job | [Commands](../src-tauri/src/translation/commands.rs), [runtime admission](../src-tauri/src/translation/runtime/mod.rs), [job ownership](../src-tauri/src/translation/runtime/lifecycle.rs) |
| Resolve the installed model, select a device and load one session per job | [Model catalog and installer](../src-tauri/src/translation/models), [inference](../src-tauri/src/translation/inference) |
| Read the source, translate blocks in document order and publish progress | [Document runtime](../src-tauri/src/translation/runtime/document.rs), [live reader](../src-tauri/src/translation/runtime/document/live_draft.rs) |
| Preserve source-owned links and emphasis, validate the draft and recover eligible refusals | [Source planning](../src-tauri/src/translation/passage_markup/planning.rs), [draft validation](../src-tauri/src/translation/passage_markup/validation.rs), [reader reconstruction](../src-tauri/src/translation/passage_markup/restore.rs), [recovery](../src-tauri/src/translation/passage_markup/recovery.rs) |
| Commit the finished reader, owned images, index and translation metadata | [Translation storage](../src-tauri/src/translation/storage.rs), [derived document writer](../src-tauri/src/document_uploads/derived.rs) |
| Export the paired original or move a draft between libraries | [Pair export](../src-tauri/src/translation/export_pair.rs), [draft provenance](../src-tauri/src/translation/library_transfer.rs), [Library transfer format](library-transfer.md) |

Jobs have an 8,192-token context with 1,024 tokens reserved for output. Preflight counts the marked-up input. An admitted paragraph can still exhaust the output budget. Eligible failures can retry in up to 12 groups of complete sentences, normally up to 140 words each. One indivisible group may reach 190 words if the prompt fits. Every group must pass before the paragraph is replaced. If exact emphasis is the remaining obstacle, the formatting-review path can relax bold and italics. It preserves the checks on links and note destinations.

The runtime counts each paragraph once after recovery. Live events expose the same finalized blocks that feed the single save. A cancellation before save leaves the previous draft intact. When a rerun uses the same recorded source fingerprint and produces lower coverage, the save transaction preserves the better-covered draft. Equal coverage cannot tell which wording is better.

The live reader requests at most 32 finalized passages at once and keeps a window of up to 96 in the webview. Opening late or jumping to the latest passage can go directly to the tail. Older pages remain available from Rust. The native job keeps its passage text, formatting runs, and reader locations until the job ends, so native preview memory grows with the draft even though the visible reader stays bounded.

## Verify a release

Run these from the repository root. Model-backed acceptance uses separate tests because the normal suite runs without weights.

```sh
npm test -- --maxWorkers=2
cargo test --locked --manifest-path src-tauri/Cargo.toml --features native-translation-llama --lib
npm run desktop -- --bundles deb
```

For one real Spanish or French reader, set the model path, language and HTML input. The reader coverage test reports the saved passage outcomes.

```sh
PAPERCUT_HY_TEST_MODEL=/path/to/Hy-MT3-7B-Q4_K_M.gguf PAPERCUT_HY_TEST_LANGUAGE=fr \
  cargo test --locked --manifest-path src-tauri/Cargo.toml --features native-translation-llama \
  --lib replay_reader_coverage -- --ignored --nocapture < reader.html
```

The [acceptance suites](../src-tauri/src/translation/tests/acceptance) cover real weights, device selection, tokenization, cancellation, passage order, reader coverage and saved retries. Ordinary regressions cover refused passages, split emphasis, links, notes and saving. The illustrated EPUB regression transfers the source and English copy into a fresh Library, reopens them, and checks image bytes, markup and paired export. Other cases cover draft-only transfer, older reader-only imports and conflicting local content. Desktop command tests guard against using an English draft as a new source and loading the opt-in paragraph preview alongside a document job.

The Linux executable requires the Vulkan loader at startup even for CPU inference. Check the Debian package control metadata for `libvulkan1` and launch the installed package on a clean CPU-only system. A successful launch and a real model translation are separate checks.

## What the evidence supports

Ship the feature as a reviewable English draft. In one twelve-passage published-reference panel, eleven passages were saved in English and eight passed the combined meaning and formatting grade. The grades were bilingual AI reviews. One article changed “have requested” to “have ordered.” In a technical passage the model changed a statement about what methods *display* into one about what they *return*. A structural check can catch a damaged reference or misplaced marker while still accepting a fluent meaning error. Coverage is measurable; sentence accuracy has no calibrated percentage here. [Archived published-reference evidence](https://github.com/muhannadnouri/papercut.io/blob/202a70339d4cc9eaf0f6818b728a2be09e32c606/docs/offline-translation-published-release.md)

Keep one passage as the default. In the Intel integrated GPU chapter trial, peak sampled GPU-resident shared memory rose from 6.53 GiB with one slot to 7.54 GiB with two. Both schedules produced meaning errors. The matched NPU experiment was slower than Vulkan on both measured kernels. These measurements are specific to the tested machine, model and build. [Hardware results and chapter trials](https://github.com/muhannadnouri/papercut.io/blob/202a70339d4cc9eaf0f6818b728a2be09e32c606/docs/offline-translation.md)

For a proposed change to recovery, replay the known refusal and fresh Spanish and French controls through the saved-document path. Grade the whole sentence, omissions, emphasis scope, link and note destinations, and passages kept in the source language. The earlier context, alternate-model, seed, verifier and publisher-link comparisons are available together with their original scripts and fixtures. [Historical evaluation checkout](https://github.com/muhannadnouri/papercut.io/tree/202a70339d4cc9eaf0f6818b728a2be09e32c606/docs)

## Hardware evaluation plan

These are planning estimates for one engineer with the relevant physical devices available. Prototype and release estimates overlap. The Linux desktop build already supports Vulkan. Mobile currently excludes the native translation engine and model admission.

| Target | First experiment | Estimated effort |
| --- | --- | --- |
| NVIDIA on Linux | Start on the designated CachyOS RTX 3060 with separately labeled Linux AppImages. Record installed driver, VRAM, and artifact hashes. Run the existing Vulkan build first. Compare CPU, Vulkan and a CUDA build on that same card, driver, weights and chapters. Confirm model offload, peak VRAM, cold startup, elapsed document time, cancellation and CPU-only startup. | 1–2 days for the comparison, 3–5 days total for a first separately downloadable CUDA build. Keep the Vulkan download available. A single optional-backend distribution adds packaging work. |
| Android | Start with one physical Pixel, foreground only and one slot. Build the pinned backend with the NDK and Vulkan shaders, confirm the selected device, then compare CPU against Vulkan. Exercise model download, memory pressure, thermal throttling, cancellation, app backgrounding and restore. Verify native-library alignment and distribution builds. | 2–4 days for a physical-device prototype, roughly 1–3 weeks total for a limited device release. |
| iOS | Build the pinned backend with Metal for an arm64 device. Use a signed build on an iPhone 16 and compare foreground Metal and CPU. Measure peak memory during model load and sustained translation, thermal behavior, suspension, and safe interruption. | 2–4 days for a physical-device prototype, roughly 1–3 weeks total for a limited device release. |

Keep the engine, markup validation, recovery, and save path shared. Mobile needs its own build and model admission, memory and lifecycle checks. An artifact size describes storage only. Device recommendation should depend on completed chapters under realistic app load. Compare fresh Spanish and French drafts for omissions, factual meaning, and emphasis even when both backends accept all passages. Publish supported-device results before offering acceleration by default. A possible Fast Draft mode can accept awkward phrasing, but must retain the same document safeguards. Material changes in facts, negation, quantities and protected references count as failures.

Build references include the [pinned Rust binding's native build](https://github.com/utilityai/llama-cpp-rs/blob/b48ce80b4f2c6c0f76227be27f8cba8624f4c0dc/llama-cpp-sys-2/build.rs), [NVIDIA driver compatibility](https://docs.nvidia.com/deploy/cuda-compatibility/latest/minor-version-compatibility.html), [Android Vulkan setup](https://developer.android.com/ndk/guides/graphics/getting-started), and [Metal memory guidance](https://developer.apple.com/documentation/metal/reducing-the-memory-footprint-of-metal-apps).

### December 4 desktop verification

All eight original model-backed translation checks passed with the pinned 7B on the Core Ultra 5 325 CPU. The bilingual HTML/EPUB preview preserved the expected bold and italic phrases. Both reader coverage controls preserved a resolving backlink, and the saved retry reopened its recovered English blocks. Separately, `npm run desktop` built the Linux packages. A fresh Library running the Debian payload translated a synthetic French article. The tab spinner remained visible from Library, the live reader paused across an append, resumed following after a jump, reopened, and handed off to the corresponding paragraph on save. Sixteen of seventeen blocks were English. The paragraph with inline code retained its French text, code literal and visible label.

### Comparing the smaller translation model

With the pinned weights available, set `PAPERCUT_HY_TEST_MODEL` to a candidate GGUF and run the native test filter `compare_public_reader_drafts -- --ignored --nocapture`. The test uses the current single-slot document renderer and automatic recovery on the checked-in Spanish and French editorial and news passages. Its printed drafts are limited to these built-in fixtures. Read them against the source; the test checks coverage accounting and link destinations mechanically.

On December 4, the Core Ultra 5 325 ran each Q4_K_M candidate separately on its Intel Vulkan GPU. Each row measures one run of the same four inputs with the model already loaded. Times include passage recovery. The formatting column counts paragraphs where the renderer delivered English and marked the emphasis for review.

| Model and prompt | Model file | Time for 14 passages | In English | Formatting Needs Review |
| --- | ---: | ---: | ---: | ---: |
| 7B, current desktop prompt | 5.15 GB | 178.8 s | 14/14 | 1 |
| 1.8B, current desktop prompt handling | 1.35 GB | 52.9 s | 14/14 | 2 |
| 1.8B, model's published single-user prompt | 1.35 GB | 49.1 s | 14/14 | 1 |

The pinned binding's template matcher rendered the 1.8B input with the user marker **after** the message. A test-only comparison used the GGUF's own ordering, `<｜hy_begin▁of▁sentence｜><｜hy_User｜>` followed by the same instruction and passage, then `<｜hy_Assistant｜>`. The desktop catalog still admits only the verified 7B. [Tencent 1.8B GGUF](https://huggingface.co/tencent/Hy-MT3-1.8B-GGUF)

Bilingual AI review found meaning errors in accepted passages. With the current prompt handling, 1.8B replaced the French contrast between “here” and “there” with “he placed them side by side,” losing the two words under discussion. With its published prompt it translated *elle ne veut pas quitter la maison* as “she doesn't want not to leave the house.” In Spanish it weakened *debe* from “must” to “should.” The 7B preserved the obligation and the first French negation, but rendered *elle ne veut que reprendre les lettres* as “she does not want only to pick up the letters.” The original says she **only wants** to pick them up. Link destinations survived all three runs. These examples are grounds to keep 1.8B experimental under the agreed Fast Draft quality bar.

Of the eight existing checks, the stock 1.8B passed five, including cancellation, CPU selection and saved retry. Two assertions failed. One pins the 7B prompt, and one expects “hello” in the short paired translation. The traces show both sequences finished, so the latter result alone cannot establish a scheduling error. The eighth check reached the preview's verified-7B admission guard and stopped before translating the HTML or EPUB. A mobile pilot should measure real device memory and sustained chapter time. Revisit a user-selectable Fast Draft only after a larger held-out bilingual panel checks negation, obligations, omissions, quantities, emphasis and protected references.
