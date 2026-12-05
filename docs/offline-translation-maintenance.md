# Maintaining desktop translation

## Follow one job

Start at the [translation module guide](../src-tauri/src/translation/mod.rs).

| Responsibility | Where to look |
| --- | --- |
| Check the requested language pair, source identity and model, then reserve the job | [Commands](../src-tauri/src/translation/commands.rs), [runtime admission](../src-tauri/src/translation/runtime/mod.rs), [job ownership](../src-tauri/src/translation/runtime/lifecycle.rs) |
| Resolve the installed model, select a device and load one session per job | [Model catalog and installer](../src-tauri/src/translation/models), [inference](../src-tauri/src/translation/inference) |
| Read the source, translate blocks in document order and publish progress | [Document runtime](../src-tauri/src/translation/runtime/document.rs), [live reader](../src-tauri/src/translation/runtime/document/live_draft.rs) |
| Preserve source-owned links and emphasis, validate the draft and recover eligible refusals | [Passage markup](../src-tauri/src/translation/passage_markup), [recovery](../src-tauri/src/translation/passage_markup/recovery.rs) |
| Commit the finished reader, owned images, index and translation metadata | [Translation storage](../src-tauri/src/translation/storage.rs), [derived document writer](../src-tauri/src/document_uploads/derived.rs) |
| Export the paired original or move a draft between libraries | [Pair export](../src-tauri/src/translation/export_pair.rs), [draft provenance](../src-tauri/src/translation/library_transfer.rs), [Library transfer format](library-transfer.md) |

Jobs have an 8,192-token context with 1,024 tokens reserved for output. Preflight counts the marked-up input. An admitted paragraph can still exhaust the output budget. Eligible failures can retry in up to 12 groups of complete sentences, normally up to 140 words each. One indivisible group may reach 190 words if the prompt fits. Every group must pass before the paragraph is replaced. If exact emphasis is the remaining obstacle, the formatting-review path can relax bold and italics. It preserves the checks on links and note destinations.

The runtime counts each paragraph once after recovery. Live events expose the same finalized blocks that feed the single save. A cancellation before save leaves the previous draft intact. When a rerun uses the same recorded source fingerprint and produces lower coverage, the save transaction preserves the better-covered draft. Equal coverage cannot tell which wording is better.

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
