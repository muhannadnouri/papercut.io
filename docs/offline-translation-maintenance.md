# Maintaining offline translation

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
cargo test --locked --manifest-path src-tauri/Cargo.toml --features native-translation-vulkan --lib
npm run desktop -- --bundles deb
```

For one real Spanish or French reader, set the model path, language and HTML input. The reader coverage test reports the saved passage outcomes.

```sh
PAPERCUT_HY_TEST_MODEL=/path/to/Hy-MT3-7B-Q4_K_M.gguf PAPERCUT_HY_TEST_LANGUAGE=fr \
  cargo test --locked --manifest-path src-tauri/Cargo.toml --features native-translation-vulkan \
  --lib replay_reader_coverage -- --ignored --nocapture < reader.html
```

`PAPERCUT_HY_MT3_MODEL` supplies local GGUF weights for the optional single-paragraph preview and its model-backed checks. The development launcher also uses its presence to compile native translation. Packaged full-document jobs resolve the model installed through Translation Setup. `PAPERCUT_TRANSLATION_DEVICE_LOG=1` independently enables native placement diagnostics.

The [acceptance suites](../src-tauri/src/translation/tests/acceptance) cover real weights, device selection, tokenization, cancellation, passage order, reader coverage and saved retries. Ordinary regressions cover refused passages, split emphasis, links, notes and saving. The illustrated EPUB regression transfers the source and English copy into a fresh Library, reopens them, and checks image bytes, markup and paired export. Other cases cover draft-only transfer, older reader-only imports and conflicting local content. Desktop command tests guard against using an English draft as a new source and loading the opt-in paragraph preview alongside a document job.

The standard Linux Vulkan executable requires the Vulkan loader at startup even for CPU inference. Check the Debian package control metadata for `libvulkan1` and launch the installed package on a clean CPU-only system. A successful launch and a real model translation are separate checks.

## What the evidence supports

Ship the feature as a reviewable English draft. In one twelve-passage published-reference panel, eleven passages were saved in English and eight passed the combined meaning and formatting grade. The grades were bilingual AI reviews. One article changed “have requested” to “have ordered.” In a technical passage the model changed a statement about what methods *display* into one about what they *return*. A structural check can catch a damaged reference or misplaced marker while still accepting a fluent meaning error. Coverage is measurable; sentence accuracy has no calibrated percentage here. [Archived published-reference evidence](https://github.com/muhannadnouri/papercut.io/blob/202a70339d4cc9eaf0f6818b728a2be09e32c606/docs/offline-translation-published-release.md)

Keep one passage as the default. In the Intel integrated GPU chapter trial, peak sampled GPU-resident shared memory rose from 6.53 GiB with one slot to 7.54 GiB with two. Both schedules produced meaning errors. The matched NPU experiment was slower than Vulkan on both measured kernels. These measurements are specific to the tested machine, model and build. [Hardware results and chapter trials](https://github.com/muhannadnouri/papercut.io/blob/202a70339d4cc9eaf0f6818b728a2be09e32c606/docs/offline-translation.md)

For a proposed change to recovery, replay the known refusal and fresh Spanish and French controls through the saved-document path. Grade the whole sentence, omissions, emphasis scope, link and note destinations, and passages kept in the source language. The earlier context, alternate-model, seed, verifier and publisher-link comparisons are available together with their original scripts and fixtures. [Historical evaluation checkout](https://github.com/muhannadnouri/papercut.io/tree/202a70339d4cc9eaf0f6818b728a2be09e32c606/docs)

## General availability across platforms

Qualify the packaged reader on each supported OS and architecture. A platform can offer CPU translation once it meets the same reader-facing criteria. Acceleration additionally needs a verified device, model layer placement and usable chapter performance. Record the minimum tested memory, available storage, driver or OS version, elapsed time and peak memory for each supported configuration.

For each platform, install the model in a fresh Library, translate an unseen Spanish and French HTML article and EPUB chapter, cancel a job, restart the app, reopen a saved draft and export it with the original. Grade omissions, meaning, exact emphasis and reference destinations. Report coverage and retained originals. Test a failed or interrupted job against a previously saved draft. On mobile, also background and resume the app during generation and check the user's recovery path. Prepare the Windows, Apple Silicon, Android and iOS trials before dispatching cross-platform CI. Keep the physical Linux NVIDIA comparison deferred until the other platform build work is ready. Keep weaker-device or smaller-model results visible in the decision about the minimum hardware tier.

## Hardware evaluation plan

These are planning estimates for one engineer with the relevant physical devices available. Prototype and release estimates overlap. The Linux desktop build already supports Vulkan. Standard mobile builds omit the engine. The arm64 foreground trial opts into the same 7B weights and document checks as desktop.

| Target | First experiment | Estimated effort |
| --- | --- | --- |
| NVIDIA on Linux | The CUDA and default Vulkan packages are built. Compare CPU, Vulkan and CUDA on the same physical NVIDIA machine, driver, weights and chapters. Confirm model offload, peak VRAM, cold startup, elapsed time, cancellation and saved results. | Allow 1–2 days for physical-device and distribution qualification. |
| Windows x64 Vulkan | On a Windows x64 build host with the Vulkan SDK installed and `VULKAN_SDK` set, run `npm run desktop -- --vulkan` to build trial MSI and NSIS installers. A manual CI run with `validation_scope=desktop` builds these installers and the macOS DMGs. The default Windows release still uses CPU translation. Check the loader on a clean installation, including CPU startup when no compatible GPU is present. Confirm physical GPU layer placement on Intel hardware and run the same chapter, cancellation and save checks. | About 2–4 days for an initial qualified build with hardware access. |
| Windows x64 CUDA | Produce separate MSI and NSIS downloads. The pinned binding links cudart, cuBLAS and cuBLASLt dynamically on Windows. Stage the matching redistributable DLLs beside the executable, keep the NVIDIA driver host-supplied and qualify both installers and uninstall behavior on a clean driver-only PC. | About 3–6 additional days for packaging and qualification. |
| Apple Silicon macOS | Use the existing signed arm64 DMG. In the pinned source Metal defaults on for Apple and embeds its shader library. The backend registers as `MTL`. The arm64 device selector admits that backend and labels an accelerated session as Metal. Build with `npm run desktop` on an Apple Silicon Mac. Test a signed bundle on a physical Mac with GPU logging on and off. Compare CPU and Metal on full ES and FR chapters, measure unified-memory pressure, check cancelled and completed saves, and check protected spans. Limit Metal selection to Apple Silicon. Keep the existing x64 download and CPU translation on Intel Macs. | About 1 day for a prototype and 2–4 days total for an initial qualified arm64 build with hardware and signing access. |
| Android | Start with one physical Pixel, foreground only and one slot. Build the pinned backend with the NDK and Vulkan shaders, confirm the selected device, then compare CPU against Vulkan. Exercise model download, memory pressure, thermal throttling, cancellation, app backgrounding and restore. Verify native-library alignment and distribution builds. | 2–4 days for a physical-device prototype, roughly 1–3 weeks total for a limited device release. |
| iOS | Build the pinned backend with Metal for an arm64 device. Use a signed build on an iPhone 16 and compare foreground Metal and CPU. Measure peak memory during model load and sustained translation, thermal behavior, suspension, and safe interruption. | 2–4 days for a physical-device prototype, roughly 1–3 weeks total for a limited device release. |

On a Linux build host, install the project-pinned Android NDK plus glslc, Vulkan C++ headers and SPIR-V headers. Build a Pixel trial with `npm run android:apk:native-tts -- --translation-trial`. On a signing-capable Mac, build for an iPhone with `npm run ios:ipa:native-tts -- --translation-trial --target aarch64 --export-method debugging`. For later cross-platform CI, select `validation_scope=full` and `translation_trials=true`. The iOS CI device build checks unsigned linking; installing on an iPhone requires a signed build.

The local Android arm64 debug build produced a 578 MiB APK before model download. Its APK signature verified, all seven packaged native libraries had 16 KiB load alignment, and the translation library linked the system Vulkan loader. Physical GPU offload, sustained memory use and a signed iOS build still need verification.

Android trial builds check Vulkan arithmetic once per process before offering acceleration. A tiny matrix product with known output exercises FP32, Q4_K and Q6_K through the selected backend. If any result is wrong or the probe returns an error, Setup and translation use CPU. On the Pixel 10 Pro with PowerVR D-Series DXT-48-1536 MC1, all three products returned zero, while CPU returned approximately 256. The same check passed on Intel Vulkan as a positive control. No full Pixel GPU job should be retried until the small probe passes. Passing the probe still requires a short model-backed qualification on the device.

A four-minute generation timeout retains the affected passage. Cancellation ends the document job before its final save. For foreground trials, check the app’s job status and Android’s activity stop events to distinguish these outcomes.

The mobile trial runs one passage at a time. The OS visibility callback cancels an unfinished document when the app enters the background. A save already in progress may finish. On returning to the foreground, the user can start a new job. Test the CPU toggle as well as Vulkan on the Pixel and Metal on the iPhone. Confirm layer placement, memory pressure, sustained chapter time and interruption during both generation and save before picking supported devices. Paired ZIP export still requires the desktop file picker.

Metal on macOS can reuse the desktop model download, job lifecycle and reader. Measure the actual working set against the system’s recommended GPU working set. The GGUF file size alone cannot establish a minimum Mac RAM tier. [Upstream build guidance](https://github.com/ggml-org/llama.cpp/blob/master/docs/build.md), [Apple Metal working-set guidance](https://developer.apple.com/documentation/metal/mtldevice/recommendedmaxworkingsetsize)

Keep the engine, markup validation, recovery, and save path shared. Mobile needs its own build and model admission, memory and lifecycle checks. An artifact size describes storage only. Device recommendation should depend on completed chapters under realistic app load. Compare fresh Spanish and French drafts for omissions, factual meaning, and emphasis even when both backends accept all passages. Publish supported-device results before offering acceleration by default. A possible Fast Draft mode can accept awkward phrasing, but must retain the same document safeguards. Material changes in facts, negation, quantities and protected references count as failures.

Windows build references are the [Vulkan SDK](https://vulkan.lunarg.com/doc/sdk/latest/windows/getting_started.html) and [NVIDIA Windows toolkit guide](https://docs.nvidia.com/cuda/cuda-installation-guide-microsoft-windows/index.html). Other build references include the [pinned Rust binding's native build](https://github.com/utilityai/llama-cpp-rs/blob/b48ce80b4f2c6c0f76227be27f8cba8624f4c0dc/llama-cpp-sys-2/build.rs), [NVIDIA driver compatibility](https://docs.nvidia.com/deploy/cuda-compatibility/latest/minor-version-compatibility.html), [Android Vulkan setup](https://developer.android.com/ndk/guides/graphics/getting-started), and [Metal memory guidance](https://developer.apple.com/documentation/metal/reducing-the-memory-footprint-of-metal-apps).

### Compare CUDA and Vulkan on NVIDIA Linux

For Linux x86_64, `npm run desktop` builds the standard Vulkan Debian package, RPM and AppImage. `npm run desktop:cuda` builds all three CUDA packages under `src-tauri/target/cuda/release/bundle/`. The standard packages stay under `src-tauri/target/release/bundle/`. Separate output directories prevent Tauri from removing the other AppImage during a rebuild. Use `-- --bundles appimage` on either command for a portable build only. Use the normal Papercut Linux build dependencies. The CUDA builder additionally needs the CUDA 13.5 compiler on PATH, CCCL headers, the static CUDA runtime, cuBLAS, cuBLASLt and cuLIBOS. The release workflow installs these on a separate Ubuntu 24.04 runner. Locally built CachyOS binaries inherit that host’s system ABI. Qualify the Ubuntu-built release artifacts on supported distributions before publishing compatibility claims. The pinned backend uses its portable CUDA architecture set on release builds, starting at compute capability 7.5. It embeds native kernels and PTX for driver compilation. First use of PTX can add startup time. The user's machine supplies the NVIDIA driver. The two build flavors share the application ID, weights, translation checks and saved Library.

1. On CachyOS, close Papercut. Run `nvidia-smi --query-gpu=name,driver_version,memory.total --format=csv`, record the output, and confirm that `vulkaninfo --summary` also lists the NVIDIA GPU. NVIDIA lists driver branch 580 as the CUDA 13.x minor-compatibility floor. GPU architectures served by PTX also need a driver that understands the toolkit’s PTX version; use a current compatible driver when testing. Run `sha256sum Papercut*.AppImage` from the artifact directory to identify the exact builds. [NVIDIA compatibility](https://docs.nvidia.com/deploy/cuda-compatibility/latest/minor-version-compatibility.html)
2. Copy both AppImages into one test directory for the commands below. Run them **one at a time**, closing the first app completely before the second. If FUSE mounting is unavailable, set `APPIMAGE_EXTRACT_AND_RUN=1` for both launches. In **Translation Setup → Advanced**, enable hardware acceleration and use one passage at a time. Start each translation from its Spanish or French original. The running job should name the same physical NVIDIA GPU and the expected backend.
3. Check the native log for a **positive layer count** and the matching device's model buffer (`CUDA0` or a Vulkan buffer on the same GPU). Save the exact count. Device discovery alone only proves the driver can enumerate the card. In a second terminal, record utilization and allocated memory during the job with the sampling command below. Stop sampling with Ctrl+C. Device-wide counters also include other applications. [NVIDIA monitoring guide](https://docs.nvidia.com/deploy/nvidia-smi/index.html)
4. Use the same 7B weights, the same Spanish and French chapters and identical settings. For each backend record the first run separately, then compare the median of three reruns per chapter, alternating launch order. Measure from **Run Translation** to the completed save, record peak sampled VRAM, English coverage, retained originals and formatting-review counts. Compare the English, emphasis and links at matching paragraphs. For independent quality comparisons, export each draft before a rerun or use separate test Libraries, since the save path can retain a previous higher-coverage result.
5. Cancel a separate run during generation and reopen the last completed draft. Check it survived. For a CPU control, disable acceleration, restart a translation, and check the CPU label and absence of GPU layer placement. A CUDA initialization or load failure, zero offloaded layers or an unexpected GPU should be recorded separately from a successful timing.

```sh
chmod +x Papercut*.AppImage
PAPERCUT_TRANSLATION_DEVICE_LOG=1 ./Papercut-CUDA_1.11.3_amd64.AppImage 2>&1 | tee cuda.log
PAPERCUT_TRANSLATION_DEVICE_LOG=1 ./Papercut_1.11.3_amd64.AppImage 2>&1 | tee vulkan.log
grep -Ei 'offloaded [0-9]+/[0-9]+ layers|model buffer size' cuda.log vulkan.log
```

```sh
nvidia-smi --query-gpu=timestamp,name,utilization.gpu,memory.used --format=csv -l 1
```

### Linux package verification

On the CachyOS Intel build host, the default Vulkan and separate CUDA 13.5 builds each produced a DEB, RPM and AppImage. The CUDA AppImage measured 727 MiB and the standard one 235 MiB. Inspected package metadata declares the installed flavors mutually exclusive. The standard DEB and RPM require the Vulkan loader. The CUDA executable includes NVIDIA device code and statically linked runtime components. The driver stays on the host. Both AppImage media checks passed.

A fresh Library in each AppImage translated the Spanish control into “The **cat** is sleeping in the house,” saved it, and retained the bold word. The standard build reported 33 of 33 layers offloaded and a 4,900 MiB Vulkan model buffer on Intel. The CUDA build ran the same control on CPU when no NVIDIA device initialized. In a separate French Vulkan smoke the English sentence retained the French word *chat* in bold. Formatting and device placement passed while that word failed the meaning grade. These runs verified local device selection and CPU fallback. The physical Linux NVIDIA comparison remains open.

#### Clean install and upgrade qualification

Use separate Debian 13 and Fedora 44 x86_64 installations with an empty Papercut profile. Test both flavors with the distribution package manager. Check that the installed executable resolves its shared libraries, opens a window, and leaves the Library and model directory intact after an upgrade or flavor switch. Compare checksums of seeded files before and after. Fedora uses `dnf install --allowerasing ./<other-flavor>.rpm` for an intentional switch. Review the transaction before accepting it.

The first clean Fedora test caught a startup failure in both native packages. The CachyOS build linked the executable to `libbz2.so.1.0`, while Fedora ships `libbz2.so.1`. The Linux desktop build now links the bzip2 implementation supplied by the existing Rust dependency. Release CI checks the executable for an accidental dynamic bzip2 dependency and launches each AppImage on a fresh virtual display on the Ubuntu build runner before upload.

| Local artifact | Clean installation and launch | Upgrade tested |
| --- | --- | --- |
| Vulkan DEB and RPM | APT and DNF installed 1.11.3. All runtime symbols resolved and a Papercut window opened on each distribution. | Published 1.11.2 to candidate 1.11.3. |
| CUDA DEB and RPM | Both installed and opened a window with the NVIDIA driver absent. | Same-flavor 1.11.2 to 1.11.3. The predecessor was a test package built from the previous CUDA executable with a lower package version. |

Vulkan → CUDA → Vulkan also passed on both distributions. Each transaction removed the conflicting flavor, and both sample files retained their checksums. The tests used disposable root filesystems and a virtual display. Debian's D-Bus helper ownership and Fedora's printing group and GStreamer helper capabilities required accommodations for the single-UID namespace. Papercut itself installed through the package managers with dependency checks enabled. Checksummed sample files under the application data directory exercised preservation across transactions. Opening and exporting an actual pre-existing draft is a separate GA check.

The published 1.11.2 AppImage opened on both distributions. Replacing it in place with either local candidate failed on both. The bundled WebKitGTK and media libraries require newer glibc symbols, including `GLIBC_2.44`. Restoring the published AppImage reopened the window on both systems, with both sample files intact. Both rebuilt AppImages opened on the CachyOS build host. Use the CachyOS builds for the CachyOS hardware comparison. For public downloads, test the actual Ubuntu 24.04 release-workflow artifacts on the supported distributions and boot a clean desktop session. Do the final upgrade from the latest public version to a higher release version.

### December 4 desktop verification

All eight original model-backed translation checks passed with the pinned 7B on the Core Ultra 5 325 CPU. The bilingual HTML/EPUB preview preserved the expected bold and italic phrases. Both reader coverage controls preserved a resolving backlink, and the saved retry reopened its recovered English blocks. Separately, `npm run desktop` built the Linux packages. A fresh Library running the Debian payload translated a synthetic French article. The tab spinner remained visible from Library, the live reader paused across an append, resumed following after a jump, reopened, and handed off to the corresponding paragraph on save. Sixteen of seventeen blocks were English. The paragraph with inline code retained its French text, code literal and visible label.

### Pixel CPU comparison through Library save

The Pixel 10 Pro ran one foreground CPU job per model and document with Q4_K_M weights, one passage at a time and the same native save path. The two fixture files and reopened source snapshots matched byte for byte across model sizes. Timings run from job dispatch through save and include weight verification, model loading, translation and recovery. Both drafts were reopened from Library storage. Coverage counts include two headings per document.

| Input | 1.8B | 7B | Coverage for each | Emphasis |
| --- | ---: | ---: | --- | --- |
| Spanish workshop article | 78.52 s | 343.76 s | 8/8, zero retained | All three spans landed on the intended phrases with both models. The italicized opening time was wrong in both. |
| French folded-note EPUB chapter | 127.26 s | 427.96 s | 8/8, zero retained | 1.8B emphasized “one person” and left “only” outside. 7B preserved all three full spans, including “only one person.” |

Bilingual AI review found no missing paragraph. The Spanish source opens at 10:30; 1.8B wrote 11:30 and 7B wrote 9:30. Both retained the 11:00 reservation deadline. In French, 7B correctly described the ferry as out of service and called the message a note in the dialogue; 1.8B turned the ferry into a river in one sentence and a bus stop in another. Both called the note a ticket in the title and assigned a brother to an inanimate object. 7B also kept the French word “bac” in an otherwise English sentence. Neither draft warned about these meaning changes.

On these two documents, 7B is the better French reading draft, while 1.8B is the faster option. Neither earns a mobile-wide Recommended badge. Reproduce the fixture pair on the isolated Android trial branch with an empty app-private `pixel-save-request` for 1.8B or the string `7b` for 7B before launch. Compare persisted reader HTML; success counts alone miss the factual errors.

### Comparing the smaller translation model

With the pinned weights available, set `PAPERCUT_HY_TEST_MODEL` to a candidate GGUF and run the native test filter `compare_public_reader_drafts -- --ignored --nocapture`. The test uses the current single-slot document renderer and automatic recovery on the checked-in Spanish and French editorial and news passages. Its printed drafts are limited to these built-in fixtures. Read them against the source; the test checks coverage accounting and link destinations mechanically.

On December 4, the Core Ultra 5 325 ran each Q4_K_M candidate separately on its Intel Vulkan GPU. Each row measures one run of the same four inputs with the model already loaded. Times include passage recovery. The formatting column counts paragraphs where the renderer delivered English and marked the emphasis for review.

| Model and prompt | Model file | Time for 14 passages | In English | Formatting Needs Review |
| --- | ---: | ---: | ---: | ---: |
| 7B, current desktop prompt | 5.15 GB | 178.8 s | 14/14 | 1 |
| 1.8B, current desktop prompt handling | 1.35 GB | 52.9 s | 14/14 | 2 |
| 1.8B, model's published single-user prompt | 1.35 GB | 49.1 s | 14/14 | 1 |

The pinned binding's template matcher rendered the 1.8B input with the user marker **after** the message. A test-only comparison used the GGUF's own ordering, `<｜hy_begin▁of▁sentence｜><｜hy_User｜>` followed by the same instruction and passage, then `<｜hy_Assistant｜>`. The optional verified 1.8B pack now uses this single-user template for document jobs; 7B keeps its existing prompt. [Tencent 1.8B GGUF](https://huggingface.co/tencent/Hy-MT3-1.8B-GGUF)

Bilingual AI review found meaning errors in accepted passages. With the current prompt handling, 1.8B replaced the French contrast between “here” and “there” with “he placed them side by side,” losing the two words under discussion. With its published prompt it translated *elle ne veut pas quitter la maison* as “she doesn't want not to leave the house.” In Spanish it weakened *debe* from “must” to “should.” The 7B preserved the obligation and the first French negation, but rendered *elle ne veut que reprendre les lettres* as “she does not want only to pick up the letters.” The original says she **only wants** to pick them up. Link destinations survived all three runs. These examples are grounds to keep 1.8B experimental under the agreed Fast Draft quality bar.

Of the eight existing checks, the stock 1.8B passed five, including cancellation, CPU selection and saved retry. Two assertions failed. One pins the 7B prompt, and one expects “hello” in the short paired translation. The traces show both sequences finished, so the latter result alone cannot establish a scheduling error. The eighth check reached the preview's verified-7B admission guard and stopped before translating the HTML or EPUB. A mobile pilot should measure real device memory and sustained chapter time. The smaller pack is now an optional experimental install. A Recommended label still needs a larger held-out bilingual panel covering negation, obligations, omissions, quantities, emphasis and protected references.

### Next mobile model trials

Gemma 4 E2B with LiteRT-LM is the first acceleration candidate for the Tensor G5. The LiteRT team describes Pixel 10 TPU support for this model. A device-specific binary and dispatch runtime are required. Check actual offload, the exact saved English and latency against CPU before integrating a backend. See the [maintainer’s Pixel support thread](https://huggingface.co/litert-community/gemma-4-E2B-it-litert-lm/discussions/32) and [Google’s model card](https://huggingface.co/google/gemma-4-E2B-it).

TranslateGemma 4B is a second, translation-specific candidate for the same documents. The team's earlier measured candidate was 12B. Grade inline formatting before investing in packaging: the larger candidate frequently lost markup. Google targets the 4B size at mobile and edge devices, but this project's Pixel offload and document quality remain unmeasured. [Google’s TranslateGemma release](https://blog.google/innovation-and-ai/technology/developers-tools/translategemma/)
