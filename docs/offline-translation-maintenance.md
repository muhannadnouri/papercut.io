# Maintaining offline translation

The desktop catalog includes Hy-MT3 7B Q8_0 as an experimental 8.73 GB download. It shares the 7B prompt and recovery rules with Q4_K_M. To compare them, translate the same Spanish and French documents with the same device and passage settings. Record elapsed time, offloaded layers and peak GPU memory, then reopen both drafts and compare coverage, meaning, emphasis and links. The mobile catalog retains its two Q4_K_M choices.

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

Jobs have an 8,192-token context with 1,024 tokens reserved for output. Preflight counts the marked-up input. An admitted paragraph can still exhaust the output budget. Eligible failures can retry in up to 12 groups of complete sentences, normally up to 140 words each. One indivisible group may reach 190 words if the prompt fits. Every group must pass before the paragraph is replaced. If exact emphasis is the remaining obstacle, the formatting-review path can relax bold and italics. This applies to paragraphs and leaf block quotations. Struck words keep their own marker, and an underlined external URL must preserve both its exact visible label and its source-owned destination. Sentence grouping recognizes a complete parenthesized page citation before the next sentence.

When exact recovery rejects a source word boundary, a review attempt can leave just the split word plain. For example, in French `<em>grandes table</em>s`, it keeps the emphasis on the preceding word and submits the complete word `tables` to the model. This applies to attribute-free bold or italic elements containing simple text followed immediately by more letters. The saved English carries **Formatting Needs Review**. If the selective attempt fails validation, the existing broader emphasis fallback still runs. Cancellation or a timeout ends the attempt. Every group and its protected links must pass before the saved passage is replaced.

In a Hy-MT3 7B Q4_K_M save-and-reopen check, two split-word passages per language (Spanish and French) retained their other emphasis and numbered notes. The intact-word control in each language kept both emphasis spans without a review label. These checks cover where the markup lands on short passages. Longer passages still need a meaning and emphasis review.

For a saved `invalid-draft`, use the local saved-pair acceptance check and inspect both `draft_check` and the reopened passage. A passing harness also covers successful preservation of the original. Count recovery only when the target passage actually reopens in English. Mismatched tags, missing tag whitespace and a malformed paragraph wrapper are structural failures. The reason alone does not establish a token limit or identify which source element triggered the failure.

### Diagnosing saved formatting refusals

Check the saved-retry log before choosing a recovery experiment. `recovery_check=no-safe-groups` means the planner could not build eligible groups. A short, single-sentence passage can reach this outcome even when the whole passage fits the model. `draft_check=format-source-word-boundary` points to a boundary in the source markup. A footnote immediately following a grouped quantity and sentence period is one example. `draft_check=format-linked-symbol` means the source and draft disagree on a protected boundary, which can happen even when both contain the same footnote URL. Compare its attachment to the surrounding text before changing validation.

A Hy-MT3 7B Q4_K_M Vulkan trial compared two whole-passage attempts when grouped recovery found no safe cut. One used the existing intact path for saved invalid drafts through a test input. The other removed attribute-free bold and italics, checked the token budget, validated the translation and published it with **Formatting Needs Review**. Both used the existing 190-word ceiling. Neither route is enabled as a new automatic fallback.

| Generic one-sentence control | What to check after reopening | Intact markup | Relaxed emphasis |
|---|---|---|---|
| ES: An inspector leaves a bridge open because only the north crossing still needs inspection. | Preserve negation, the limiting “only”, italics on the inspector, bold on the crossing and the note after the bridge. | Meaning, both spans and the note passed. | Meaning and note passed. Both spans lost, review label present. |
| FR: A museum lends an old map to the town hall and keeps the only copy. | Identify the lender and borrower, keep the note after the map, bold on the old map and italics on the only copy. | Meaning, both spans and the note passed. | Note and loan direction passed. “Ancient” narrows “old”. Both spans lost, review label present. |

Both versions preserved the reference and return destinations. Prefer testing intact recovery first on short passages with no safe cut. Compare reopened meaning and note scope against the original, including passages the normal validator accepts despite semantic errors. The relaxed attempt produced no additional English on these controls. A review label explains lost emphasis but cannot account for a changed claim.

For a bounded intact replay, start with saved formatting refusals for which the group planner found no safe cut. Count words on the source block, excluding the saved review label. For blocks of at most 190 words, pass the intact model input through the loaded model’s prompt-budget check before generation. Run the exact markup validator, save and reopen. Grade the closing claim, the words covered by each emphasis span, the text on both sides of each note and the reciprocal link. Count refusals and word-limit exclusions separately.

In a Hy-MT3 7B Q4_K_M Vulkan follow-up, eight of twelve remaining Spanish blocks met both limits. Four blocks of 349–538 words were excluded before generation. Three of the eight reopened in English with the final claim, emphasis and note placement preserved on bilingual AI review. One used a distracting literal metaphor. The other five retained their originals: three drafts dropped a required marker, one had mismatched tags and one failed the English word-boundary check. Four of these five refusals were short quotations with a trailing note. Keep the intact retry experimental while checking independent Spanish and French saved refusals. A formatting warning cannot recover a missing note anchor.

When diagnosing a long formatting refusal, record the word positions of eligible cuts and include the start and end of the paragraph. A paragraph can have several valid cuts and still have no complete plan if one interval exceeds the intact-group limit. Check the punctuation on both sides of the reference: a period before a superscript note and a period after it present different text to the sentence segmenter.

A planner-only Spanish and French trial tested a period after a full word, followed by a verified superscript and then a capitalized sentence. Both positive controls split after the note and reassembled to the exact source HTML, including emphasis and the reference. Six controls covering a missing backlink, an abbreviated title and a lowercase continuation stayed intact. Both two-sentence quotation controls exposed a limit: the same rule cut between the opening and closing guillemets. Exact HTML reassembly proves that the markup survives splitting; each translation request can still lose the context that identifies the speaker. Before testing model output, require an eligible cut to keep a quotation together and check how much coverage that restriction costs.

A follow-up planner trial checked quote scope before accepting a cut. Its fresh Spanish and French controls placed a verified note immediately after an emphasized sentence. In each language, the planner split the ordinary case and the case with a quotation already closed. It withheld the cut inside guillemets, curly double quotes, straight double quotes and nested quotes, and after an unmatched opener or closer. All 16 decisions matched expectations. Each permitted split reassembled to the original HTML. These controls exercise double-quote conventions within one block; they do not establish support for dialogue marked with dashes or quotations spanning paragraphs.

For an end-to-end grade, inspect the first referring expression in each reopened group. A trial restored English and preserved the emphasized spans and reciprocal notes, yet left a Spanish pronoun in the English where its antecedent was in the preceding group. Grade that as a meaning defect even when the paragraph passes structural validation. Keep the boundary change experimental pending independent bilingual trials with dependent and self-contained group openings.

A paired saved-retry trial used [eight generic Spanish and French passages with grading criteria](../src-tauri/tests/fixtures/translation/pronoun-cut-grades.json). Each started as a constructed formatting refusal. Both arms used Hy-MT3 7B Q4_K_M on Intel Vulkan and excluded cuts inside double quotations. When the usual cut put *Ella* or *Elle* first in a group, the candidate chose an already eligible cut within 12 words of that position, nearest the usual target group size. Four cuts moved. Both arms saved and reopened six English passages; two quotations with no eligible cut stayed in the source language.

| Reopened case | Usual cut | Nearby cut |
|---|---|---|
| Spanish pump | “Ella” appeared as a name. | “It” correctly referred to the pump. |
| Spanish door attendant | “Doorman” and “Ella” obscured who spoke. | “She” referred back correctly, but “landlady” changed the occupation. |
| French valve | “It” referred to the valve. | Same meaning. |
| French stage manager | Correct role and pronoun; the visit became a performance. | Restored the visit, but the stage manager became a director. |

The two independent controls had identical English text across arms. The two quoted announcements preserved their content. All eight notes kept their labels, destinations, backlinks and attachment to the marked noun in both arms. Emphasis stayed in place even when the noun itself was mistranslated. Keep the usual cut: pronoun errors fell from two to zero in the four targeted passages, but the role substitutions and unchanged coverage give insufficient evidence for enabling a general rule. Measure how often split pronouns cause material errors in naturally occurring saved retries before broadening the experiment.

For a retrospective pronoun audit, match the saved source, reopened English and selected group boundaries from the same retry. A candidate cut in a planner trace can go unused. Count a split only when the chosen group sizes or offsets put the pronoun at the start of a later group. Grade what the English refers to, including faithful noun repetitions. Keep paragraph openings, punctuated forms outside the tested rule, source-language fallbacks and outputs without a boundary trace separate. Deduplicate repeated runs on the same passage and exclude authored pronoun controls when estimating how often the problem occurs. A single confirmed case warrants a regression example; it does not establish the benefit of changing the default.

A fresh same-model trial generated and saved the first drafts before identifying eligible refusals. Hy-MT3 7B Q4_K_M ran one passage at a time on Intel Vulkan. Each language contributed nine hash-selected local manual sentences with test markup, six additional short quotations with trailing notes and four authored controls covering decimals, years, quotations and noun phrases. The 38 passages were new to the trial. Their note markup was constructed for evaluation. Only the three actual formatting refusals without a safe cut received a token-checked intact retry.

| Language | First drafts in English | Eligible retries | Additional English after reopening |
|---|---:|---:|---:|
| Spanish | 17/19 | 2 | 0 |
| French | 18/19 | 1 | 0 |

Both languages refused a decimal immediately followed by a verified superscript note. Repeating the intact request reproduced the source-boundary rejection. The other Spanish draft again failed the protected linked-boundary check. All three reopened with the original wording. The 35 accepted passages kept their saved contents, and the note labels, destinations and backlinks survived in all 38. The six accepted authored controls preserved their closing claims, emphasis and note placement. An accepted French manual sentence translated “sparse files” as “empty files”, illustrating the difference between coverage and meaning.

Keep the unconditional intact attempt out of **Retry Originals** for current same-model formatting refusals. The three eligible cases give limited evidence about frequency, but none benefited. For the decimal cases, evaluate whether an unambiguous amount and its verified note can be validated together across decimal-comma and decimal-point notation. Include changed scale, changed units and a note moved to a second occurrence of the amount before considering any validation change.

A decimal-footnote trial replayed the two saved decimal refusals above with Hy-MT3 7B Q4_K_M on Intel Vulkan. The experimental validator matched the verified note ID, digits on each side of the separator and the first unit or scale word following the note. It allowed one or two fractional digits and required a unique literal amount in each passage. No floating-point rounding or model prompt change was involved. Both passages reopened in English with the bold number, superscript, destination and backlink intact. Spanish preserved the combined cost of both buildings and the earlier budget’s narrower scope. French preserved the combined volume and the restriction to the first tank on the technical sheet, with a minor agreement error (“1.25 liter”).

| Controlled draft change | Observed decision |
|---|---|
| Change decimal comma to point while preserving the unit | Accepted in both languages |
| Change 1.25 to 1250, or replace the immediate unit with kilograms | Rejected in both languages |
| Give two occurrences of 1.25 and move the note to the second | Rejected, but an unmoved note in the same repeated-value control was also rejected |
| Keep the amount and unit but change the reporting actor | Accepted in both languages |
| Change liters per minute to liters per hour, or million liters to million gallons | Both incorrect drafts accepted; their faithful counterparts also accepted |

Keep this trial out of shipping validation. A matching scale word such as “million” gives no evidence about what is counted, and a matching unit such as “liters” leaves the denominator of a rate unchecked. Any narrower proposal should demonstrate that it can identify the end of the complete measurement and abstain on unsupported continuations and repeated values. The controls use constructed drafts to expose validator behavior; only the two saved refusals went through model generation.

A narrower trial required the verified decimal note to be followed by a spelled-out liter unit at the end of both passages, allowing a final period. It excluded earlier digits, scale words and trailing phrases. Four synthetic saved refusals ran through intact retry, save and reopen with the same 7B model on Intel Vulkan. The shipping baseline kept all four originals. The candidate recovered one:

| Passage | Reopened result |
|---|---|
| French, amount at the end | “After rinsing, the tank still contained **2.75**¹ liters.” Meaning, bold scope, note position, destination and backlink passed. |
| Spanish, amount at the end | Kept in Spanish. The generated draft failed the target-side word-boundary check. |
| Earlier Spanish cost and French tank examples | Both kept in the original. The cost used a scale word and the volume was followed by a qualifying clause. |

All three retained originals preserved the bold amount and linked superscript. In constructed drafts the candidate rejected changed digits, changed immediate units, trailing rates and repeated amounts. Moving a rate to the start exposed the limit: Spanish “Cada minuto” and French “Chaque minute” could both become “Every hour” while the bold amount and final unit still matched. These were deliberately incorrect drafts supplied to the validator. The one reopened English passage had no such error. Keep the shipping rule. Before testing a measurement-only exception, count saved refusals where the entire field consists of the amount, note and unit. None of these four passages qualifies.

An end-of-quotation footnote experiment compared Hy-MT3 7B Q4_K_M saved retries on four fresh Spanish and four fresh French passages. For a whole quoted paragraph with one verified reciprocal numbered note at the end, the trial withheld the anchor from the model and restored the source element after the translated closing quote. English coverage went from 7/8 to 8/8. The two mid-sentence notes and two ordinary links used the existing path and kept their placement and wording. The candidate preserved emphasis on all four quotations and corrected a premature closing quote in French. The recovered Spanish quotation used “file” where the surrounding sentence meant an archive building. Structural acceptance alone cannot grade word sense.

Running the same experiment only after unsuccessful saved recovery preserved the text, emphasis and links of all seven previously accepted controls and recovered the eighth. This also preserved the French baseline’s premature closing quote. In each language, injected controls with a missing or incorrect backlink, duplicate destination ID, ordinary numbered link, internal note or multiple references skipped the extra generation. A missing closing quote and a simple missing final sentence were rejected.

Equal sentence counts failed as a completeness check in both languages. A draft split the first sentence into two and lost the final statement about a ferry. The trial accepted it. A faithful draft merged the same two sentences and was rejected. Keep the fallback experimental. Use the [bilingual quotation grading fixture](../src-tauri/tests/fixtures/translation/quotation-completeness-grades.json) when testing whether translating source sentences separately improves recall of the final statement without breaking emphasis or note placement.

A follow-up used the same Hy model and six [fresh ES/FR controls](../src-tauri/tests/fixtures/translation/quotation-sentence-grades.json) for three saved-reader runs: shipping recovery, a whole quotation with its final note held aside, and one model call per Unicode sentence with the outer quotation marks and note restored at the end. Each sentence had to validate before publishing the passage. Grade the reopened English against the named actors and objects as well as the final claim. Both experimental strategies produced English for all six and preserved the six final claims and reciprocal notes. On four pronoun-sensitive controls the intact quotation preserved the referent in 4/4 and the sentence strategy in 1/4. The other two controls passed in both. Both cross-sentence italic spans kept their intended words after splitting, but became two adjacent runs separated by an unstyled space. Prefer intact context for further recovery research. These results do not establish a general completeness test.

When comparing saved quotation recoveries, grade each source passage once across all available drafts. A fallback that saved the same paragraph as the intact attempt contributes no additional recovery. Inspect the final assertion, its speaker, and meaning-bearing terms earlier in the quotation. A correct ending can coexist with a material vocabulary error. For exact formatting, compare the scope of both nested quote delimiters and every emphasis span: a closing quote can move inside italics even when all the intended words remain italicized. Check the superscript after the outer closing quote and follow its destination and backlink. Report exact passes, punctuation-only defects and material meaning failures separately. The best available draft per passage measures what a reviewer could accept; it does not validate automatic selection.

A source-guided punctuation trial used eight fresh synthetic quotations (four Spanish, four French) with a single emphasized inner quotation and a terminal reciprocal note. Half the sources emphasized the inner closing quote; half ended emphasis immediately before it. Hy-MT3 7B Q4_K_M produced seven English passages through the saved-retry harness. A local postprocessor compared the source and reopened English DOMs. Where the two quotation pairs, the single emphasis span and the reference were unambiguous, it moved only the existing inner closing character across the emphasis boundary. For example, a source ending in `cerrado.</em>’”` calls for `closed.</em>'"` in a draft using straight English quotes. A publisher placing the closer inside emphasis gets the opposite treatment.

Two English passages needed and received a correction, three already matched, and two were skipped. Of the skipped English cases, one had correct emphasis plus trailing whitespace and one had a malformed outer close. One Spanish passage stayed in the source language. After serialization and reparse, visible body text, superscript labels, note destinations and backlinks were unchanged in both documents. Constructed controls exercised both movement directions and unchanged ownership in each language (8 decisions), plus missing, ambiguous and nonadjacent delimiters (16 abstentions). This was a read-side feasibility test on already reopened HTML. Before enabling it, repeat the comparison in the Rust restore path through Library save and reopen, including idempotence and abstention on apostrophes or malformed quotes.

The [Rust repeated-save test](../src-tauri/src/translation/tests/quotation_emphasis.rs) applies the candidate to restored English, persists the variant with `persist_rendered`, reopens the Library reader, and repeats the correction and save on that reader. Fourteen constructed cases cover inward and outward moves, already-correct publisher styling, a malformed outer quote, an ambiguous apostrophe and a broken backlink. Exactly four moves were required on the first write and zero on the second. Each reopened body matched the independently specified expected reader, including emphasis, visible text and both link directions. Replaying the eight saved model outputs from the preceding trial through the same two writes corrected one Spanish and one French edge on the first pass and none on the second. The malformed English and retained Spanish passed through unchanged. The experiment supports enabling this narrow correction on validated English with a single unambiguous span and a verified terminal note when integrating quotation recovery. Its scope is punctuation styling; it supplies no additional evidence for accepting refused translations.

The production paragraph restore path now applies this correction after the English draft passes marker validation and its source-owned elements have been rebuilt. It uses the planner’s verified note URL and reads the original paragraph before replacing its children. Both ordinary translation and grouped recovery use this path. A broken backlink, ambiguous punctuation or unsupported markup leaves the emphasis boundary alone. The repeated-save regression exercises production restoration on both writes and compares the entire reopened reader DOM with the expected document. Existing Library entries receive the correction only if the affected passage is translated again.

A packaged Linux desktop smoke test used Hy-MT3 7B Q4_K_M with two new Spanish and two new French garden quotations. Each language had one inner closing quote outside italics and another inside bold. In all four passages the saved HTML, reopened reader and exported English HTML agreed on the text, emphasized characters and terminal superscript. Both link directions survived, and each ZIP contained the byte-identical original HTML.

Only one of the four quotations passed all grades in English. The Spanish garden opening announcement preserved the claim and bold closing quote. The French courtyard closure became “the court remains closed” and gained an extra closing quote, with the wrong emphasis boundary. The Spanish courtyard closure and French garden opening remained explicitly marked originals after an invalid draft. Keep the source-guided correction limited to unambiguous accepted English. Successful export preserves a draft faithfully even when its wording or punctuation needs review.

Replaying just the two refused synthetic quotations with their note targets on the same Intel Vulkan backend reproduced both refusals. The packaged drafts record only `invalid-draft`. The instrumented first-pass replay identified `xml-unclosed-tag` in `finish_prose`: each model response emitted `</a data-pc="1">` where the footnote opening marker belonged, then supplied the expected numbered superscript and a closing `</a>`. Both exact and relaxed-emphasis recovery reported `no-safe-groups`. Neither produced another draft for the quotation.

A diagnostic replay removed only that stray slash from each captured answer and passed the result through normal Rust validation and restoration. Spanish preserved the speaker and the claim “the courtyard is still closed.” The raw draft italicized the inner closing quote one character too far; existing restoration moved it outside italics. French preserved the guide’s announcement that the garden opens tomorrow and kept the inner closing quote inside bold. Both restored notes followed the outer quote with the source label, destination and backlink. These grades concern the replayed outputs; the original packaged run did not retain its rejected text.

A narrowly scoped repair merits a regression trial: recognize a single malformed opener for the expected terminal verified note, then repeat full validation before restoring source-owned links. Test wrong IDs, changed labels, duplicate anchors, unrelated links and ambiguous markup before enabling it. No runtime repair was enabled by this experiment.

A local final-claim verifier trial used eight new intact quotations (four Spanish, four French). Hy-MT3 7B Q4_K_M generated the eight English drafts through the intact-quotation save and reopen trial. All eight preserved their final claim and reciprocal note on inspection. Each source also had three authored English controls: a faithful one-sentence merge, a complete omission of the ending, and a related ending with a material detail removed or changed. The [fixture](../src-tauri/tests/fixtures/translation/final-claim-verifier-grades.json) contains the fixed instruction, full inputs, expected grades and observed votes. Qwen3-4B-Instruct-2507 Q4_K_M saw only the instruction and one source/draft pair at a time. The user message was `Source: {source}\nEnglish draft: {draft}`. The local llama.cpp b12992 run used ChatML, greedy decoding and a PASS/FLAG output grammar.

The verifier flagged 8/8 complete omissions and 4/8 altered endings. It cleared 8/8 reopened Hy drafts and 6/8 faithful merges. That gives 4/16 misses and 2/16 false alarms, with two misses and one false alarm in each language. Removing “only” twice escaped detection, as did changing “after” to “during” and “before Monday” to “on Monday”. Keep the check in offline evaluation. Before considering automatic retries, measure genuine errors and false alarms on independently sampled longer drafts, and grade whether retrying a flagged passage improves it. The controlled error frequencies do not estimate how often users would see a flag.

The frozen verifier was then run on longer, unedited Hy drafts. Twelve independently sampled local manual paragraphs (six per language, 65–114 words) all reopened with faithful final claims. Qwen cleared all twelve, so this sample only measured false alarms (0/12). A separate authored challenge set tested eight 76–89-word passages with scope, near misses, time corrections and pronouns. The verifier flagged the one incorrect final claim and two of seven correct ones. All 20 original drafts and the three flagged retries reopened with their numbered notes and backlinks. The translator received the entire quotation each time. The retry added a single final-claim reminder. It received neither a reference translation nor the correct answer.

One assistant graded anonymized, shuffled English versions against their sources before the arm labels and verifier decisions were revealed. All three flagged pairs tied on final meaning and whole-passage quality: no fixes or regressions. The incorrect time expressions remained wrong in both versions. Keep this verifier in offline evaluation. One naturally generated error provides little evidence about miss rate, and the retries produced no reader benefit here. [Sample identities, challenge passages, votes and blind grades](../src-tauri/tests/fixtures/translation/long-final-claim-grades.json)

An event-time retry trial used Hy-MT3 7B Q4_K_M on Intel Vulkan. Four fresh Spanish and four fresh French quotations ran through the intact-quotation saved-retry harness twice. The second generation received the same source and an extra instruction to match each time to its event, resolve relative times and distinguish reports from corrections. Every passage received both treatments, including faithful controls. The previously published Spanish timetable reversal ran last as a separate holdout. One bilingual AI grader scored shuffled, arm-masked drafts after reopening. All 18 outputs reopened in English with the numbered note at the end and its backlink intact.

Both versions passed 3/4 Spanish and 1/4 French passages. Four fresh pairs passed twice and four failed twice, giving zero whole-passage fixes or regressions. Both versions invented an evening for an unspecified Spanish time and dropped the explicit afternoon from a French time. The retry restored “scoreboard” in one French passage while still translating five minutes before noon as 11:59. The holdout also failed twice. Its reported times were 8:40 and 8:45 before the correction exchanged them. Baseline gave 8:55 and 8:59, and the retry gave 9:25 and 9:29. Keep this prompt out of automatic recovery. This paired trial measured retry quality only. It did not test a trigger or estimate the frequency of clock errors in user documents. [Sources, instruction, reopened drafts and grades](../src-tauri/tests/fixtures/translation/event-time-retry-grades.json)

A publisher can write a footnote link as a full URL even when both ends are present in the reader. Papercut verifies that the reference and its return arrow point to unique IDs on the same publisher page and that the arrow belongs to the target note. It saves the original URLs. If the forward reference has no role, a single superscript number or a bold bracketed number can verify the return arrow only. This lets the note body translate without guessing where to attach an ordinary link in English.

A numbered footnote can touch a year, as in “en 2014³” or “en 2014.³”. Unicode groups those digits into one word. The validator compares the source-owned note, the four digits immediately before it and any intervening sentence period against the English draft. Signed values, decimal and grouped numbers, ordinary links and exponents do not qualify for this exception. It applies wherever the model draft is validated, including sentence recovery.

When opening an older Library draft, Papercut refreshes its retry count once for the updated recovery rules. A saved retry verifies the source fingerprint and compares each retained block with the source at the same position. HTML attributes may appear in a different order. The text, attribute values, element nesting and sibling order must still match. After upgrading from an earlier matcher, discard and restart an interrupted **Retry Originals** job if its checkpoint no longer matches. Earlier versions numbered matched passages differently, so continuing one could put recovered text in the wrong paragraph. A portable HTML export alone lacks this Library provenance.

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

For a private saved-reader pair, `reopen_local_recovery_pair` retries the marked originals and writes the reopened reader locally. Set `PAPERCUT_TEST_PAIR` to a private directory containing `source` and `draft`, plus the model and language variables above. The ignored `diagnose_retained_formatting` check takes the same inputs and probes just the intact passages previously retained for formatting. Test logs distinguish validator refusals from the absence of a safe sentence cut. For note placement, compare the entire English phrase on both sides of the superscript. Matching URLs, labels and order can still put a note between an adjective and its noun.

The standard Linux Vulkan executable requires the Vulkan loader at startup even for CPU inference. Check the Debian package control metadata for `libvulkan1` and launch the installed package on a clean CPU-only system. A successful launch and a real model translation are separate checks.

### Grade the phrase a note supports

In a small Hy-MT3 7B Q4_K_M saved-retry control, six Spanish and six French sentences each had one numbered note. All twelve reopened in English with the original link. In both languages the model translated an emphasized adjective before its noun but kept the note beside the adjective: for example, “the *technical*² inspection” when the source cited the complete inspection. All four such cases missed the intended end of the phrase. The eight controls placed the note correctly: an unstyled noun phrase, a note specifically on a styled noun, a clause before a comma, and a report followed by another action, in each language. The styled-noun controls also showed awkward or over-specific English. Grade wording separately from placement. A rule that moves every note to the end of a noun phrase would damage the noun-specific controls.

### Grouped numbers touching a footnote

Keep ambiguous three-place numbers out of automatic numeric recovery. In twelve synthetic Hy-MT3 7B Q4_K_M controls on Intel Vulkan (six Spanish and six French), the raw English preserved the intended cited value in five Spanish and three French passages. All twelve kept the superscript marker at the cited number. The shipping validator retained all twelve originals on reopening. A correct marker alone cannot establish the magnitude.

| Source-only decision tested before generation | Correct | Wrong | Abstained |
| --- | ---: | ---: | ---: |
| Interpret a repeated separator in two three-place numbers as grouping | 2 | 2 | 8 |
| Require an immediately preceding multiplication or division whose exact result resolves the cited number | 4 | 0 | 8 |

Each language used an explicit product, an explicit quotient, a visitor-count range, a three-decimal sensor range, and two controls with an unrelated calculation. For example, the equations `15 × 500 = 7,500` and `15 ÷ 2 = 7,500` resolve to different English values. The experimental check compared the English result and the source-owned note marker at that result. All four equation drafts passed. Changing the magnitude by a factor of 1,000, substituting a different link marker, or moving the marker off the number was rejected in each case. These constructed equations demonstrate feasibility for that notation only. Keep both rules out of the shipping pipeline until representative passages establish a coverage gain.

## What the evidence supports

Ship the feature as a reviewable English draft. In one twelve-passage published-reference panel, eleven passages were saved in English and eight passed the combined meaning and formatting grade. The grades were bilingual AI reviews. One article changed “have requested” to “have ordered.” In a technical passage the model changed a statement about what methods *display* into one about what they *return*. A structural check can catch a damaged reference or misplaced marker while still accepting a fluent meaning error. Coverage is measurable; sentence accuracy has no calibrated percentage here. [Archived published-reference evidence](https://github.com/muhannadnouri/papercut.io/blob/202a70339d4cc9eaf0f6818b728a2be09e32c606/docs/offline-translation-published-release.md)

Keep one passage as the default. In the Intel integrated GPU chapter trial, peak sampled GPU-resident shared memory rose from 6.53 GiB with one slot to 7.54 GiB with two. Both schedules produced meaning errors. The matched NPU experiment was slower than Vulkan on both measured kernels. These measurements are specific to the tested machine, model and build. [Hardware results and chapter trials](https://github.com/muhannadnouri/papercut.io/blob/202a70339d4cc9eaf0f6818b728a2be09e32c606/docs/offline-translation.md)

For a proposed change to recovery, replay the known refusal and fresh Spanish and French controls through the saved-document path. Grade the whole sentence, omissions, emphasis scope, link and note destinations, and passages kept in the source language. The earlier context, alternate-model, seed, verifier and publisher-link comparisons are available together with their original scripts and fixtures. [Historical evaluation checkout](https://github.com/muhannadnouri/papercut.io/tree/202a70339d4cc9eaf0f6818b728a2be09e32c606/docs)

## General availability across platforms

Qualify the packaged reader on each supported OS and architecture. A platform can offer CPU translation once it meets the same reader-facing criteria. Acceleration additionally needs a verified device, model layer placement and usable chapter performance. Record the minimum tested memory, available storage, driver or OS version, elapsed time and peak memory for each supported configuration.

For each platform, install the model in a fresh Library, translate an unseen Spanish and French HTML article and EPUB chapter, cancel a job, restart the app, reopen a saved draft and export it with the original. Grade omissions, meaning, exact emphasis and reference destinations. Report coverage and retained originals. Test a failed or interrupted job against a previously saved draft. On mobile, also background and resume the app during generation and check the user's recovery path. Prepare the Windows, Apple Silicon, Android and iOS trials before dispatching cross-platform CI. Keep the physical Linux NVIDIA comparison deferred until the other platform build work is ready. Keep weaker-device or smaller-model results visible in the decision about the minimum hardware tier.

## Hardware evaluation plan

These are planning estimates for one engineer with the relevant physical devices available. Prototype and release estimates overlap. The Linux desktop build already supports Vulkan. Regular arm64 Android builds include CPU translation with downloadable 1.8B and 7B models. Vulkan remains a separate Android trial. iOS translation still requires an opt-in build.

| Target | First experiment | Estimated effort |
| --- | --- | --- |
| NVIDIA on Linux | The CUDA and default Vulkan packages are built. Compare CPU, Vulkan and CUDA on the same physical NVIDIA machine, driver, weights and chapters. Confirm model offload, peak VRAM, cold startup, elapsed time, cancellation and saved results. | Allow 1–2 days for physical-device and distribution qualification. |
| Windows x64 Vulkan | On a Windows x64 build host with the Vulkan SDK installed and `VULKAN_SDK` set, run `npm run desktop -- --vulkan` to build trial MSI and NSIS installers. A manual CI run with `validation_scope=desktop` builds these installers and the macOS DMGs. The default Windows release still uses CPU translation. Both Vulkan installers require the system Vulkan loader, normally supplied by the graphics driver. On a machine without it, use the default CPU installers or install the [official Vulkan Runtime](https://vulkan.lunarg.com/sdk/home#windows). With the loader present, the Vulkan build can fall back to CPU on a machine without a supported adapter. Confirm physical GPU layer placement on Intel hardware and run the same chapter, cancellation and save checks. | About 2–4 days for an initial qualified build with hardware access. |
| Windows x64 CUDA | Build with CUDA Toolkit 12.8 and `npm run desktop:cuda -- --bundles msi,nsis`. Dispatch CI with `validation_scope=windows-cuda`. Download `papercut-windows-cuda-nsis` for interactive installation or `papercut-windows-cuda-msi` for MSI deployment. Both include the runtime and cuBLAS. The NVIDIA driver comes from the host. | On a driver-only PC, confirm CUDA layer offload during translation, compare the same chapter on CPU, cancel a job and reopen the saved draft. |
| Apple Silicon macOS | Use the existing signed arm64 DMG. In the pinned source Metal defaults on for Apple and embeds its shader library. The backend registers as `MTL`. The arm64 device selector admits that backend and labels an accelerated session as Metal. Build with `npm run desktop` on an Apple Silicon Mac. Test a signed bundle on a physical Mac with GPU logging on and off. Compare CPU and Metal on full ES and FR chapters, measure unified-memory pressure, check cancelled and completed saves, and check protected spans. Limit Metal selection to Apple Silicon. Keep the existing x64 download and CPU translation on Intel Macs. | About 1 day for a prototype and 2–4 days total for an initial qualified arm64 build with hardware and signing access. |
| Android | Start with one physical Pixel, foreground only and one slot. Build the pinned backend with the NDK and Vulkan shaders, confirm the selected device, then compare CPU against Vulkan. Exercise model download, memory pressure, thermal throttling, cancellation, app backgrounding and restore. Verify native-library alignment and distribution builds. | 2–4 days for a physical-device prototype, roughly 1–3 weeks total for a limited device release. |
| iOS | Build the pinned backend with Metal for an arm64 device. Use a signed build on an iPhone 16 and compare foreground Metal and CPU. Measure peak memory during model load and sustained translation, thermal behavior, suspension, and safe interruption. | 2–4 days for a physical-device prototype, roughly 1–3 weeks total for a limited device release. |

On a Linux build host, install the project-pinned Android NDK plus glslc, Vulkan C++ headers and SPIR-V headers. Build a Pixel trial with `npm run android:apk:native-tts -- --translation-trial`. On a signing-capable Mac, build for an iPhone with `npm run ios:ipa:native-tts -- --translation-trial --target aarch64 --export-method debugging`. For later cross-platform CI, select `validation_scope=full` and `translation_trials=true`. The iOS CI device build checks unsigned linking; installing on an iPhone requires a signed build.

The local Android arm64 debug build produced a 578 MiB APK before model download. Its APK signature verified, all seven packaged native libraries had 16 KiB load alignment, and the translation library linked the system Vulkan loader. The Pixel offload results follow. Sustained memory use on a lower-memory phone and a signed iOS device run remain open.

Android trial builds check Vulkan arithmetic once per process before offering acceleration. A tiny matrix product with known output exercises FP32, Q4_K and Q6_K through the selected backend. If any result is wrong or the probe returns an error, Setup and translation use CPU. On the Pixel 10 Pro with PowerVR D-Series DXT-48-1536 MC1, all three products returned zero, while CPU returned approximately 256. The same check passed on Intel Vulkan as a positive control. No full Pixel GPU job should be retried until the small probe passes. Passing the probe still requires a short model-backed qualification on the device.

On the same Pixel, a separate trial using llama-cpp-2 0.1.161 and serialized Vulkan submissions passed the arithmetic check. The driver rejected a flash-attention shader during inference. With ordinary attention and cooperative matrices disabled, the 7B GPU completed both short passages with the same text as CPU. Generation for the pair took 137.6–150.4 seconds on GPU and 40.0–45.5 seconds on CPU. These timings exclude model load and save.

For the longer Spanish 1.8B passage, CPU / half GPU / full GPU took 15.3 / 124.4 / 51.5 seconds, including 5.7 / 16.6 / 14.5 seconds to first token. Subsequent generation ran at 10.8 / 1.0 / 2.8 tokens per second. CPU won all four short and longer Spanish/French comparisons. The measurements establish the slowdown on this device and configuration. They do not isolate a particular driver or kernel bottleneck. The regular arm64 APK uses CPU. A different GPU family can qualify independently with the arithmetic probe followed by a matched chapter, save, cancel and thermal test.

A four-minute generation timeout retains the affected passage. Cancellation ends the document job before its final save. For foreground trials, check the app’s job status and Android’s activity stop events to distinguish these outcomes.

The mobile trial runs one passage at a time. The OS visibility callback stops generation when the app enters the background. A save already in progress may finish. On returning to the foreground, Resume Translation can reuse completed passages. Test the CPU toggle as well as Vulkan on the Pixel and Metal on the iPhone. Confirm layer placement, memory pressure, sustained chapter time and interruption during both generation and save before picking supported devices. Paired ZIP export still requires the desktop file picker.

Metal on macOS can reuse the desktop model download, job lifecycle and reader. Measure the actual working set against the system’s recommended GPU working set. The GGUF file size alone cannot establish a minimum Mac RAM tier. [Upstream build guidance](https://github.com/ggml-org/llama.cpp/blob/master/docs/build.md), [Apple Metal working-set guidance](https://developer.apple.com/documentation/metal/mtldevice/recommendedmaxworkingsetsize)

Keep the engine, markup validation, recovery, and save path shared. Mobile needs its own build and model admission, memory and lifecycle checks. An artifact size describes storage only. Device recommendation should depend on completed chapters under realistic app load. Compare fresh Spanish and French drafts for omissions, factual meaning, and emphasis even when both backends accept all passages. Publish supported-device results before offering acceleration by default. A possible Fast Draft mode can accept awkward phrasing, but must retain the same document safeguards. Material changes in facts, negation, quantities and protected references count as failures.

The [Windows installer qualification](https://github.com/muhannadnouri/papercut.io/actions/runs/47518083321) installed, opened and uninstalled the CPU and Vulkan MSI and NSIS packages on four fresh Windows Server runners. The CPU runners used no Vulkan runtime. The Vulkan runners had the official x64 loader and a Hyper-V display adapter. These checks cover startup and packaging; physical GPU layer placement requires a Windows GPU.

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

#### Regular Android release APK

The arm64 release APK built with `npm run android:apk:release` passed manifest, ABI and 16 KiB alignment verification. The Pixel 10 Pro received an in-place update using its existing local test signer. Android reported a non-debuggable install. This exercises the normal release payload; public signing and upgrade from the published version still need a separate distribution check.

In Translation Setup, the existing 7B pack remained installed. Installing the 1.35 GB Hy 1.8B pack through its own Install button completed and exposed the Remove action. A fresh Spanish HTML file was imported through Android’s file picker. The operator explicitly selected 1.8B and ran translation on CPU. After force-stopping Papercut and cold-launching it, the original and English draft both appeared in the Library. The reopened reader identified Hy-MT3 1.8B Q4_K_M and displayed the heading and both paragraphs in English. The museum’s opening remained **09:15** and its closing remained *18:45*, with the intended emphasis. Free admission and the digits 12:15 survived, but “el marcador final” became “the final marker” instead of “the final score.” Count this as complete coverage with a meaning error.

A second Pixel smoke imported a short French EPUB with an explicit French language declaration. Preflight initially selected Spanish, so the tester selected French. With the regular release payload and 1.8B on CPU, tapping Cancel after one passage showed Cancelled and left the five saved drafts intact. In a separate run, pressing Home after one passage and returning showed Cancelled and the same five drafts. Starting again completed all five blocks, retained zero originals and added exactly one draft. After a cold launch the Library listed both the source and the new draft. The English reader preserved the two times, negation, quantities and all three emphasis spans. It used the ambiguous “window” for the ticket counter. The two visible headings had the same title.

Android GA still needs a higher-version distribution-signed candidate tested over the public install with Library content present. If the public baseline cannot install translation packs, test model retention separately between two distribution-signed, model-capable builds. The Pixel has the local test signature. Keep its Library intact. Also run a sustained chapter, cancellation and process loss under memory pressure on a lower-memory arm64 phone. Preflight now reads the stored reader’s declared language, including regional tags, and permits a manual override. Verify the French default on the distribution candidate. Broader device and bilingual evidence is needed for any Recommended badge or Android GPU claim.

### Comparing the smaller translation model

With the pinned weights available, set `PAPERCUT_HY_TEST_MODEL` to a candidate GGUF and run the native test filter `compare_public_reader_drafts -- --ignored --nocapture`. The test uses the current single-slot document renderer and automatic recovery on the checked-in Spanish and French editorial and news passages. Its printed drafts are limited to these built-in fixtures. Read them against the source; the test checks coverage accounting and link destinations mechanically.

On December 4, the Core Ultra 5 325 ran each Q4_K_M candidate separately on its Intel Vulkan GPU. Each row measures one run of the same four inputs with the model already loaded. Times include passage recovery. The formatting column counts paragraphs where the renderer delivered English and marked the emphasis for review.

| Model and prompt | Model file | Time for 14 passages | In English | Formatting Needs Review |
| --- | ---: | ---: | ---: | ---: |
| 7B, current desktop prompt | 5.15 GB | 178.8 s | 14/14 | 1 |
| 1.8B, current desktop prompt handling | 1.35 GB | 52.9 s | 14/14 | 2 |
| 1.8B, model's published single-user prompt | 1.35 GB | 49.1 s | 14/14 | 1 |

The pinned binding's template matcher rendered the 1.8B input with the user marker **after** the message. A test-only comparison used the GGUF's own ordering, `<｜hy_begin▁of▁sentence｜><｜hy_User｜>` followed by the same instruction and passage, then `<｜hy_Assistant｜>`. The optional verified 1.8B pack now uses this single-user template for document jobs; 7B keeps its existing prompt. [Tencent 1.8B GGUF](https://huggingface.co/tencent/Hy-MT3-1.8B-GGUF)

Bilingual AI review found meaning errors in accepted passages. With the current prompt handling, 1.8B replaced the French contrast between “here” and “there” with “he placed them side by side,” losing the two words under discussion. With its published prompt it translated *elle ne veut pas quitter la maison* as “she doesn't want not to leave the house.” In Spanish it weakened *debe* from “must” to “should.” The 7B preserved the obligation and the first French negation, but rendered *elle ne veut que reprendre les lettres* as “she does not want only to pick up the letters.” The original says she **only wants** to pick them up. Link destinations survived all three runs. These examples inform the quality warning for the optional smaller pack.

Of the eight existing checks, the stock 1.8B passed five, including cancellation, CPU selection and saved retry. Two assertions failed. One pins the 7B prompt, and one expects “hello” in the short paired translation. The traces show both sequences finished, so the latter result alone cannot establish a scheduling error. The eighth check reached the preview's verified-7B admission guard and stopped before translating the HTML or EPUB. A mobile pilot should measure real device memory and sustained chapter time. The smaller pack is a regular optional install. A Recommended label still needs a larger held-out bilingual panel covering negation, obligations, omissions, quantities, emphasis and protected references.

### Gemma 4 E2B on the Pixel 10 Pro

An isolated Android LiteRT-LM v0.20.1 runner used the same eight source blocks per document as the Hy Library trial above. Each block used Papercut’s HTML instruction and numbered emphasis markers in a fresh greedy conversation on one loaded engine. The CPU bundle was 2.59 GB and the Tensor G5 bundle was 3.21 GB (decimal). Both came from revision `2e12bfd869b2962984f97a1f2a26807316d534cc`. The trial used the Google Tensor dispatch library from Maven version 2.4.1. The driver created an Edge TPU context and delegated the compiled prefill and decode subgraphs. CPU helper graphs also ran. [Model bundles](https://huggingface.co/litert-community/gemma-4-E2B-it-litert-lm/tree/2e12bfd869b2962984f97a1f2a26807316d534cc) · [Google’s NPU runtime guide](https://developers.google.com/edge/litert/next/litert_lm_npu)

Run order was TPU, CPU, CPU, TPU. Each run started a fresh process. Passage times include conversation setup and generation. Model initialization is measured separately. Median time to first token comes from the runtime, and decode rate is weighted by decode time. The two runs on each backend produced identical text.

| Backend and pass | Model init | Spanish, 8 blocks | French, 8 blocks | Median first token | Decode tokens/s |
| --- | ---: | ---: | ---: | ---: | ---: |
| TPU 1 | 1.58 s | 24.95 s | 25.96 s | 0.13 s | 17.77 |
| CPU 1 | 2.62 s | 22.78 s | 24.23 s | 0.70 s | 23.77 |
| CPU 2 | 0.84 s | 27.55 s | 32.92 s | 0.88 s | 18.17 |
| TPU 2 | 1.80 s | 25.20 s | 26.20 s | 0.13 s | 17.55 |

The TPU consistently shortened the wait for the first token. The faster backend for the complete panel changed between passes. Papercut displays a passage after validation, so passage completion is the relevant reader-facing measure. The Hy timings above include additional verification, recovery and persistence work.

Both Gemma backends correctly italicized 10:30 and kept the 11:00 deadline. Both changed claiming a reserved turn into picking up a table. Each translated the out-of-service ferry correctly in one paragraph and left the destination as “the bac” in the next. Both wrote “its brother” and rendered the instruction to come back as “Returns.” Both preserved the negative statements about the boat and the garden. Five of six emphasis spans covered the intended English phrase. The bold restriction lost “only” from its scope on both backends. The CPU also turned the second note into a bill. These are bilingual AI grades on two documents.

Both backends returned text for all 16 blocks. Two per backend included Markdown fences, which Papercut’s passage validator rejects on the first attempt. The trial did not invoke recovery, cancellation or Library save.

#### Save and reopen on the Pixel

An isolated Android trial APK ran the production importer, document renderer, automatic recovery and Library writer. An on-device LiteRT-LM worker verified the appropriate bundle by SHA-256 and loaded it once per document. The trial used one short passage at a time. Each backend started with an empty trial Library. All four saved drafts were read back by their returned Library URLs and graded against the reopened sources. The first two source snapshots matched the prior Hy trial byte for byte.

| Document | Blocks including headings | CPU through reopen | TPU through reopen | Passages automatically recovered, CPU / TPU |
| --- | ---: | ---: | ---: | ---: |
| Spanish umbrella workshop HTML | 8 | 38.66 s | 38.63 s | 2 / 1 |
| French folded-note EPUB | 8 | 29.84 s | 37.02 s | 0 / 1 |
| New Spanish library notice HTML | 5 | 23.03 s | 17.79 s | 1 / 0 |
| New French station EPUB | 6 | 21.78 s | 18.48 s | 0 / 0 |

Time starts after import at job dispatch and ends when the saved HTML is read back. One run per document/backend, CPU panel first. Each TPU job created an Edge TPU context and delegated prefill and decode. All 27 blocks per backend reopened in English with zero retained originals or formatting warnings. Recovery made two generation calls for each recovered block. All 11 emphasis tags and the Spanish publisher-link destination survived on each backend. Ten spans covered the intended scope. The folded-note chapter still emphasized “one person” with “only” outside the bold span.

Bilingual AI review found no missing block. The new Spanish draft kept the separate staff and public opening times, the Sunday exception, quantities, negation and link. Both new French drafts distinguished the train ticket from the note, kept Monday evening, the denial and “only once,” but mistranslated the luggage counter as “the instruction.” Its 18:45 closing time became “twenty-five past” on CPU and “nine-fifteen” on TPU, despite the next sentence saying five minutes remained at 18:40. The earlier chapter still left “bac” untranslated and attributed a brother to the ferry. These errors passed validation. Keep Gemma experimental. It materially shortened the two earlier Hy jobs, but these results do not establish a consistent TPU advantage or adequate factual accuracy to ship a second mobile runtime.

#### Clock consistency and one guided retry

Twenty newly authored passages (ten Spanish, ten French) produced 60 drafts. Both Q4_K_M Hy models ran on workstation CPU with their respective paragraph prompts. Gemma E2B used the Pixel CPU. Six previously saved outputs covered the workshop opening and station closing times, including Gemma TPU. This was an inference and detector trial. It did not change the app or benchmark device speed.

The experimental check compares normalized readings in source and draft, allowing equivalent 12/24-hour forms and sentence reordering. It abstains when it cannot pair the readings. Bilingual AI grading scored the clock value and its association with the event. Durations, vehicle names and general translation quality were graded separately from clock errors. An abstention on an erroneous draft counts as a miss.

| Fresh drafts (20 per model) | Clock errors | Flagged | Missed | False alarms / clock-correct drafts |
| --- | ---: | ---: | ---: | ---: |
| Hy-MT3 1.8B | 5 | 4 | 1 | 0/15 |
| Hy-MT3 7B | 1 | 0 | 1 | 0/19 |
| Gemma E2B | 5 | 5 | 0 | 0/15 |

The check caught three of four known errors, including both changed workshop openings, and correctly left both accurate Gemma workshop drafts alone. It abstained on the Gemma CPU station closing rendered as “twenty-five past.” In the fresh set it missed a lost ten minutes next to a UTC reference and 7B’s “five minutes to five” for 16:45. The small French duration error (3 h 15 became 3 h 45 with Hy 1.8B) is outside the clock metric.

A separate authored set exposed failure modes that the fresh model drafts missed: seven of 14 erroneous clock alternatives were flagged. Three accepted alternatives swapped times between events. Four more were missed through abstention. One of 23 clock-correct controls triggered a false alarm when a score of 12:15 appeared beside an actual clock time. A further changed-duration control did not trigger.

All twelve flagged model drafts received one greedy retry with source-derived numerical clock hints. Four corrected the clock (Hy 1.8B 1/5, Hy 7B 1/1, Gemma 2/6). The other eight still had wrong or incomplete times. Two became unparseable to the checker on retry. In four cases the retry explicitly passed the clock comparison, and all four had the right time, although Gemma still called a bus a car. The TPU station retry ran on the Pixel TPU; Hy retries, including the known workshop cases, ran on the workstation. These are clock repairs, not release or save-path acceptance numbers.

Keep the checker diagnostic. Before enabling retries, test a rule that associates a time with a specific event, excludes scores and references, and accepts a second draft only on a positive match with existing meaning and markup checks. Challenge it with unseen event swaps, omitted readings, AM/PM and valid rewordings.

#### Retrying times tied to specific events

Five Spanish and five French passages each ran through three models with their usual paragraph prompt and two greedy retries. Hy ran on workstation CPU, Gemma E2B on Pixel CPU. One retry appended an event/time hint. The other changed the source spelling inside the original emphasis span to an equivalent 24-hour reading before translating. Bilingual AI grading required the right event and time, the intended emphasis and preservation of the surrounding claims, including scores and negation.

| Model | First drafts flagged | Good hinted repairs among flagged | Good normalized repairs among flagged | Good normalized drafts across all ten |
| --- | ---: | ---: | ---: | ---: |
| Hy 1.8B | 1 | 0/1 | 1/1 | 6/10 |
| Hy 7B | 2 | 1/2 | 2/2 | 10/10 |
| Gemma E2B | 4 | 3/4 | 4/4 | 9/10 |

All seven flags identified actual errors. The detector also abstained on two wrong 1.8B readings, including a quarter to midnight for 22:45. Hints led 1.8B to echo instructions in all ten cases. A 7B hinted repair spelled out the correct 18:15 and preserved bold but the strict numerical acceptance check abstained. With normalized source times, every flagged passage passed both the check and whole-passage review.

Across the other passages, the normalized 1.8B draft got the marked 22:45 right and changed “does not leave at midnight” to “does not leave until midnight.” The check accepted it. Other 1.8B failures turned a score into a marker, a ferry into a bus, and a closing event into a statement that the counter is closed. Gemma called the ferry a shuttle. These examples include retries run for comparison even when the initial draft did not trigger one.

Fifteen constructed controls tested the decision separately. The detector caught both event swaps and left all five clean controls alone. It abstained on a changed score and a score exchanged with a clock. The strict replacement check also abstained on misplaced and overly wide emphasis, but accepted a reversed ticket restriction, a changed secondary time and an omitted admission sentence. Keep automatic clock replacement disabled. If revisited, test a localized edit to an unambiguously paired clock span, with every other word and marker preserved, on held-out sources.

### TranslateGemma 4B on the Pixel CPU

The Pixel 10 Pro translated the same eight blocks from the umbrella workshop HTML and eight from the folded-note EPUB used for the Hy save tests. Each block used the original numbered HTML markers. A standalone arm64 runner used the regular Android build's llama.cpp CPU libraries, six threads, a fresh model context per document, cleared passage history and greedy decoding. TranslateGemma used its translation prompt with the marked source as input. Both Hy models used Papercut's respective prompts. The 4B Q4_K_M file was 2,489,909,760 bytes, SHA-256 `81200d03e843d2ec1ece6eeafe7d13cb6e5211e1fcd336ade55790b683a08330`. [Pinned quantization](https://huggingface.co/mradermacher/translategemma-4b-it-GGUF/tree/d37868f759d2f817a43d28dd80cf9f982ffa62fd)

TranslateGemma produced English for all 16 blocks. Four Spanish blocks and zero French blocks returned the complete input tag structure and marker IDs. Two of the six emphasis spans survived with the intended scope: free registration and the Spanish photo instruction. The French garden denial survived in meaning; the word “not” appeared between literal Markdown asterisks. The output lost emphasis on high tide and on “only one person.”

Bilingual AI review found errors independent of markup. The workshop became a restaurant, 10:30 became 12:30 PM and the 11:00 reservation deadline became 1:00 PM. The €4 price of a box of spare parts became a price per part. TranslateGemma kept the repair counts and the waiting-list order. In French it translated the ferry as a pier, then as the market, and ended with Madeleine seeing the key as unnecessary. The source says it had ceased to seem useless. The boy's distinction between passing by and taking the boat survived.

The matched CPU runner measured model load plus the sum of passage inference times. It ran once per model/document, in order (TranslateGemma, Hy 1.8B, Hy 7B), without controlling device temperature. It excludes import, recovery and Library save. Times in seconds for Spanish/French were 151.4/157.8 for TranslateGemma, 119.5/184.4 for Hy 1.8B, and 380.7/415.7 for Hy 7B. On the desktop Intel Vulkan GPU the same TranslateGemma files took 21.9/19.9 seconds. Offload shortened inference and reproduced the two wrong Spanish times and French destination error.

Both Hy sizes preserved all six numbered tags in the raw Pixel outputs. Both misplaced the Spanish opening time numerically, even though the italics covered its correct location. For French, 1.8B left “only” outside the bold span and italicized the untranslated word “pas”; 7B emphasized “only one person” and the English “not.” Keep the previous saved-document grades separate because the save pipeline can retry individual passages.

### Xiaomi, NVIDIA Riva and NVIDIA Bolt on the same passages

Each model received all 16 numbered HTML blocks on both the Intel integrated GPU (Vulkan) and the Pixel CPU. The desktop log reported all model layers offloaded. Models ran sequentially per device with greedy decoding, one passage at a time and a fresh load for each document. Riva used its language-pair system tag, Xiaomi used its source/target language-name prompt and Bolt used Papercut’s markup instruction with thinking disabled. Results below concern raw model output. They do not predict how many passages Papercut would recover and save.

- [Xiaomi MiLMMT-46-4B-v1.0](https://huggingface.co/xiaomi-research/MiLMMT-46-4B-v1.0) used this [2.49 GB quantization](https://huggingface.co/mradermacher/MiLMMT-46-4B-v1.0-GGUF/tree/3d05b58ace3d89a89af0574cdc49c84567f33969).
- [NVIDIA Riva-Translate-4B-Instruct-v2](https://huggingface.co/nvidia/Riva-Translate-4B-Instruct-v2) used this [2.76 GB quantization](https://huggingface.co/bankiel-nv/Riva-Translate-4B-Instruct-v2-GGUF/tree/b42c70abc85c1a0b7311db267b2b27b01ceb4d5d). NVIDIA lists Mistral NeMo 12B Base in its model metadata.
- [NVIDIA Nemotron 3.5 Bolt E2B](https://huggingface.co/nvidia/NVIDIA-Nemotron-3.5-Bolt-E2B-2GB) used the [official 4.09 GB Q4_K_M file](https://huggingface.co/nvidia/NVIDIA-Nemotron-3.5-Bolt-E2B-2GB/tree/2d9e14bfc11f514814d65fd3c1f7126ded6cc524). It is a general-purpose post-trained Gemma 4 E2B derivative.

Bolt kept the venue, both Spanish times, waiting-list order, repair counts and all three Spanish spans on both devices. It kept the garden denial and the sense of the ending in French. It also translated the ferry as a barge, left “bac” untranslated in the destination and placed “only” outside the bold span. Riva produced 11:15 for 10:30, sent Madeleine to “the prom” and changed seeing only one person into seeing nobody. Its desktop version preserved a bold noun phrase even as it reversed the sentence; its Pixel version lost the bold tag as well.

For the standard 12B Mistral NeMo, the multilingual Instruct checkpoint would be the relevant desktop comparison. Mistral lists French and Spanish among its strengths, but its published general benchmarks do not establish passage fidelity. The compact Riva derivative already provides a directly relevant evaluation of this family. A 12B mobile trial has lower priority than resolving the smaller candidates’ observed errors. [Mistral NeMo release](https://mistral.ai/news/mistral-nemo/) · [Mistral model status](https://docs.mistral.ai/models/mistral-nemo-12b-24-07)

| Model | Intel Vulkan ES / FR, seconds | Pixel CPU ES / FR, seconds | Blocks with exact tag structure and IDs, Intel / Pixel (of 16) |
| --- | --- | --- | --- |
| TranslateGemma 4B | 21.9 / 19.9 | 151.4 / 157.8 | 4 / 4 |
| Riva 4B v2 | 22.9 / 21.4 | 153.3 / 166.6 | 11 / 11 |
| Bolt E2B | 18.0 / 15.6 | 150.9 / 166.1 | 16 / 16 |
| Xiaomi MiLMMT 4B | 20.2 / 20.4 | 147.8 / 169.6 | 14 / 15 |

Xiaomi correctly translated the note in the title, both workshop times, the garden denial and the key's changed significance on both devices. It kept “only one person” fully bold. It called the workshop a restaurant and translated the destination as the market after correctly identifying the same ferry in the preceding paragraph. On desktop all six inline spans survived, although two outer paragraph wrappers were missing. On the Pixel five spans were exact: the model opened a second italic tag after “not” in place of closing the first one. The draft therefore fails exact emphasis on that passage.

On this pair, prioritize Xiaomi and Bolt for a held-out save/reopen comparison against Hy, including retries, warnings and fidelity to the actor and destination. This pilot does not justify shipping either candidate. Defer Pixel acceleration until a candidate passes that comparison. Drop TranslateGemma and Riva from this mobile evaluation round.

### Pixel held-out HTML and EPUB save test

The unseen Spanish article concerns an evening visit to an archive. The French EPUB chapter follows Lucie and a ferryman’s notebook. There are eight body paragraphs and three headings across the pair. The EPUB importer exposes both the book title and the chapter heading. Each document contains four emphasis spans. The exact synthetic inputs and paragraph-by-paragraph grading criteria are checked in together. [Archive and ferry fixtures](../src-tauri/tests/fixtures/translation/archive-and-ferry/RUBRIC.md)

All four models used the same Pixel CPU with six inference threads, greedy decoding, one slot and a fresh model load per document. An isolated Android trial app ran Papercut’s import, recovery, save and Library reopen paths with a local inference adapter. The adapter used each model’s prompt and a simplified input-length check for these short passages. The times below cover model loading through save. Import and reopen were timed separately. Each timing is a single observation on the phone.

Bilingual AI review graded the reopened English against the source. An emphasis span passes if it covers the corresponding words, including a restriction such as “only.” A wrong time can have correctly positioned italics and still fail meaning.

- Xiaomi preserved the refund conditions, the porter opening the door and the meeting point under the bridge. It changed 20:15 to 8:45 and generated an incoherent ferry departure time for 18:45. Lucie’s destination and the cabin key both became a shed. The French restriction lost “only” from the bold span. The denial survived in meaning, but bold moved from the negation to “sell.”
- Bolt kept the Spanish clock’s numbers but called the neighborhood archive a “file.” In French, the ferry became a bus, then the destination remained “bac,” and the instruction to wait *there* lost its location. The cabin and shed keys stayed distinct. Like Xiaomi, Bolt put bold on “two people” and “sell” instead of “only two people” and the negation.
- Hy 1.8B preserved the scope of all eight emphasis spans, including “only two people” and the denial “didn’t.” Its Spanish opening time became “fourteen hours,” the French ferry left at 19:45 instead of 18:45, and the guard became a goalkeeper. The destination remained “bac” in the second mention. The EPUB needed a fresh run after Android recorded a self-exit of the trial app. The reported French time covers the successful run.
- Hy 7B correctly identified the ferryman, the guard and both keys. It changed the archive opening to 20:30 and omitted “the ferry leaves” from the father's note, leaving only a quoted time. The second mention of the ferry again remained “bac.” It preserved all eight emphasis spans.

| Model | Spanish job (seconds) | French job (seconds) | Blocks saved / reopened | Exact emphasis |
| --- | ---: | ---: | ---: | ---: |
| Xiaomi MiLMMT 4B | 71.9 | 85.6 | 11/11 | 6/8 |
| NVIDIA Bolt E2B | 95.3 | 103.2 | 11/11 | 6/8 |
| Hy-MT3 1.8B | 72.4 | 69.5 | 11/11 | 8/8 |
| Hy-MT3 7B | 225.7 | 269.1 | 11/11 | 8/8 |

The reopened source matched byte-for-byte across models for each document. All eight successful jobs accepted each block on its first generation. None retained an original or invoked automatic passage recovery. Two independent renderer regression tests passed for triggering recovery and cancelling during it. The drafts demonstrate that an intact tag and a successful save can coexist with a wrong fact or a missing event.

Neither challenger earns a Pixel acceleration test on this evidence. Hy 1.8B remains an optional install. The following experiment tests whether an event-and-time check could detect and repair those failures.

### Event times in reopened archive and ferry drafts

The existing event checker examined the 44 English blocks reopened from the eight Pixel jobs above. Source and English blocks were matched by reader section and inline markers were numbered again in document order. The text of each of the eight clock paragraphs matched the corresponding raw call from the successful run. Bilingual AI grading required the time to belong to the correct event. For example, a correct time without the ferry departure fails this grade.

| Pixel model | Archive opens at 20:15 | Ferry departs at 18:45 |
| --- | --- | --- |
| Hy 1.8B | Missed “fourteen hours” | Flagged 19:45 |
| Hy 7B | Missed 20:30 | Missed the omitted ferry and departure |
| Xiaomi | Missed 8:45 in the afternoon | Missed an incoherent departure time |
| Bolt | Abstained on the correct numerical time | Missed the substitution of a bus for the ferry |

The checker flagged one of seven defective event/time pairs and abstained on six. It raised zero false alarms on the single clock-correct pair. All 36 other blocks produced abstentions. The Spanish future tense and archive are outside the checker's event vocabulary. In French, a missing ferry or an unfamiliar event wording can remove the facts needed to compare the two sides. The simpler clock-only checker also flagged Bolt’s French paragraph, but its clock-value comparison cannot establish which vehicle departed.

Six new constructed controls challenged the event checker. A clean paragraph that reordered three distinct event/time pairs passed. A second clean paragraph reordered two departures alongside a score and a negated opening and produced an abstention. Swapping the two departures with a score present triggered a flag. Exchanging a departure time with the score produced an abstention. Both the ordinary and strict checks passed a changed secondary time in a sentence without a recognized event and a reversal of “does not leave at midnight.” The fifteen earlier controls also reproduced their recorded outcomes.

For the retry, the workstation imported the two fixtures and isolated their clock paragraphs. Each Hy model generated one draft from the original and one from a copy with only the marked clock spelling changed to an equivalent 24-hour time. The harness ran the usual CPU model prompt, validated the output against the original paragraph, saved it in an isolated Library with the production draft writer and reopened it with the reader loader. It checked the text and emphasis against the rendered result and verified that the source still matched its original snapshot. The four forced retries include three that the detector did not flag in the Pixel drafts.

The Pixel calls used greedy decoding. The matched workstation controls and retries used Papercut's native llama.cpp CPU session, one passage at a time, with the small model’s single-turn Hy template or the 7B GGUF’s chat template. Both received the same markup-preservation instruction. The runtime sampled with seed 42, temperature 0.7, top-k 20, top-p 0.6 and repetition penalty 1.05. Differences between a Pixel draft and a forced workstation retry therefore cannot by themselves be attributed to normalization.

| Matched workstation trial | Reopened control → reopened normalized retry | Whole paragraph and emphasis |
| --- | --- | --- |
| Hy 1.8B, Spanish | Fourteen hours → 20:15 | Corrected the clock. Archive, Saturday, reservation cutoff, list order and time-only italics survived. |
| Hy 1.8B, French | 19:15 → 18:45 | Restored the full, accurately emphasized ferry departure and kept the 19:00 train. Both drafts said Lucie came out of the port, losing the source's return journey. The strict checker passed the retry. |
| Hy 7B, Spanish | 20:15 → 20:15 | Both openings had the correct time and emphasis. “File” became “venue,” which still loses the specific archive. Saturday, the cutoff and list order survived. |
| Hy 7B, French | Isolated italic “at six forty-five in the evening” → ferry departs at 18:45 | Restored the missing ferry and departure verb, with italics on the clock alone. The return from the port, notebook under the bench, father's note and 19:00 last train all survived. |

All eight workstation paragraphs saved and reopened in English. Normalization repaired the marked event and time in three of four matched pairs. The fourth already had the correct numerical time. Two normalized paragraphs passed the whole-paragraph grade, Hy 1.8B Spanish and Hy 7B French. The detector would have triggered only the 1.8B French retry. Its surviving direction error illustrates what the strict check overlooks. Keep this experiment diagnostic. There is no evidence here for automatically replacing a saved paragraph or changing either model's release status.

The [observed detector verdicts and control texts](../src-tauri/tests/fixtures/translation/archive-and-ferry/clock-check-grades.json) and [meaning and emphasis rubric](../src-tauri/tests/fixtures/translation/archive-and-ferry/RUBRIC.md) accompany the fixtures. To repeat the matched inference and Library readback, run from the repository root with the two catalog-pinned GGUF files in `.cache/`.

```sh
for size in 1.8B 7B; do
  id=hy-mt3-7b-q4-k-m
  if [ "$size" = 1.8B ]; then id=hy-mt3-1.8b-q4-k-m; fi
  PAPERCUT_HY_MODEL_ID="$id" PAPERCUT_HY_TEST_MODEL="$PWD/.cache/Hy-MT3-$size-Q4_K_M.gguf" \
    cargo test --locked --manifest-path src-tauri/Cargo.toml --features native-translation-vulkan \
    --lib replay_archive_ferry_clocks -- --ignored --nocapture || exit 1
done
```

### Resuming an interrupted translation

Papercut checkpoints each finalized passage in the local Library database before reporting it as processed. After reopening the Translation tab, **Resume Translation** reuses those passages and processes the remaining ones. A passage interrupted during generation starts again. **Cancel** discards that job’s progress. Backgrounding a mobile app preserves completed passages for a foreground resume.

The checkpoint belongs to the original reader contents, model and settings. A retry also depends on the saved draft it was repairing. A changed input requires a fresh job. Restoring a checkpoint preserves accepted markup and retained originals. Completion publishes one Library copy and removes the private checkpoint in the same transaction.

#### Hosted recovery checks

- On the iPhone 17 Pro simulator (iOS 26.4), Hy-MT3 1.8B on CPU recovered from a process kill after Spanish passage 1 of 2. It saved both English passages, translated a three-passage French EPUB, and reopened the drafts after another cold launch. Virtual Metal loaded all 33 layers and handled cancellation, but the accelerated Spanish job hit both passage deadlines. Physical iPhone performance remains open. [Simulator recovery and reader](https://github.com/muhannadnouri/papercut.io/actions/runs/47518403080) · [Accelerated job](https://github.com/muhannadnouri/papercut.io/actions/runs/47514826916)
- On hosted Apple silicon, 7B CPU recovered into one Library reader, retained Spanish bold and French EPUB italics, and cancelled during generation. The packaged arm64 app launched. The paravirtual Metal adapter offloaded 33 layers but timed out on the Spanish control. Measure physical Metal separately. [CPU and package checks](https://github.com/muhannadnouri/papercut.io/actions/runs/47517209626) · [Metal comparison](https://github.com/muhannadnouri/papercut.io/actions/runs/47515809448)
- On Windows Server, the Vulkan build completed its 7B save, reopen, cancellation and recovery checks on CPU. The hosted Hyper-V display adapter had no usable hardware offload. Both CPU and Vulkan MSI and NSIS installers passed clean install, launch and uninstall checks, with a compatible Vulkan loader provided for the Vulkan edition. [Translation checks](https://github.com/muhannadnouri/papercut.io/actions/runs/47519055246) · [Installer checks](https://github.com/muhannadnouri/papercut.io/actions/runs/47518083321)

### Comparing two translation runs

Give both runs the same held-out documents. Record the model revision, prompt, decoding settings, seed and device so readers can identify what changed. Grade the draft reopened from the Library. Hide the run labels, randomize the order of the two drafts and give a bilingual reviewer the full source document. For each substantive error, record the passage, the source and target wording, the error type and its severity. An omitted departure and an awkward but accurate departure should receive different grades. Record whether the review came from a professional translator or an AI grader. Professional translators working with document context and explicit error annotations produced different system rankings from crowd raters in a two-language-pair study. [Freitag et al., 2021](https://aclanthology.org/2021.tacl-1.87/)

Use challenge pairs to test the grader itself. For example, compare “the ferry leaves at 18:45” with “the bus leaves at 18:45” and include a faithful paraphrase as a control. Count missed errors, false alarms and abstentions by phenomenon. ACES found that metrics differed in which accuracy errors they detected and often favored surface overlap. For Papercut, report meaning, emphasis scope and successful save/reopen separately so a correct timestamp or intact tag cannot hide a changed event. [Moghe et al., 2025](https://aclanthology.org/2025.cl-1.4/)

For a small fixture set, publish the paired improvements, regressions and ties with their denominators, by document and language. Keep failed jobs in the completion counts and identify any pairs missing a readable draft. For a larger collection of independently sampled documents, estimate uncertainty in the quality difference by resampling matched documents with replacement, keeping each document’s passages together and recomputing the same score for both runs on each draw. Report the observed difference and a 95% bootstrap interval. This adapts Koehn’s paired sentence resampling to document-level evaluation. [Koehn, 2004](https://aclanthology.org/W04-3250/)

#### Can a verifier choose the better clock retry?

A label-masked bilingual AI regrade compared whole-passage meaning and emphasis on the archived Spanish and French clock panels. The grader saw source and candidate text without model or attempt labels. Earlier results were already known, and numerical time spellings can reveal the retry strategy. Each row counts paired attempts. The two 30-pair rows reuse the same first drafts.

| Saved comparison | Only first passed | Only retry passed | Both passed | Neither passed |
| --- | ---: | ---: | ---: | ---: |
| Clock hint on flagged drafts | 0 | 3 | 0 | 9 |
| Event hint on all drafts | 5 | 5 | 12 | 8 |
| Equivalent numerical source time on all drafts | 0 | 8 | 17 | 5 |
| Equivalent numerical source time, saved and reopened archive/ferry pair | 0 | 2 | 0 | 2 |

Six newly written two-sentence controls (three per language) then ran on workstation CPU with Hy 1.8B Q4_K_M, greedy decoding, and one retry spelling the marked source time numerically. MonoTransQuest FP32 scored each candidate's visible English against the same original source. The selector chose the higher score. Whole-passage review accepted 2/6 first drafts, 5/6 retries and 3/6 selected drafts. Exact time-span emphasis survived all twelve outputs. The scorer found one of three available repairs. It preferred the wrong Spanish workshop closing time and French visit start time. Both versions changed a French coach into a train. This passage-level experiment neither exercised Library save nor established a general preference for numerical retries. Keep verifier selection outside the runtime.

#### Local edit to a marked clock

Eight fresh passages (four per language) produced 16 first drafts on workstation CPU with Hy 1.8B and 7B, greedy decoding. A diagnostic rule matched a single affirmative event with an explicit owner, checked inline tags and destinations, and replaced only the recognized clock text. It changed one 1.8B Spanish draft from **8:24 PM** to **20:15**, preserving the ferry, boarding restriction and bold scope. It changed no French or 7B draft. Several wrong English times were in words beyond the trial parser. The four real drafts with links kept their original destinations. The trial used generated HTML passages and omitted Library serialization.

In ten constructed controls per language the rule fixed both eligible wrong clocks and left all 18 protected drafts byte-identical, including equivalent times, swapped scheduled times, missing scheduled events and changed link targets. Entire repaired HTML strings matched their expected outputs. In four additional adverse controls it edited the clock despite an omitted ticket inspection or an altered boarding/bicycle restriction elsewhere. Keep automatic repair disabled. If revisited, restrict eligibility to a passage consisting entirely of one supported event statement, and measure how many actual failures still qualify.

#### Earlier terminology as a prompt hint

Eight fresh two-sentence passages (four Spanish, four French) ran separately on each Hy Q4_K_M model on CPU, with greedy decoding and one slot. Compare the baseline markup prompt against the same prompt plus one supplied earlier source sentence and English rendering, with an instruction to reuse it only when its meaning fits. Four earlier renderings were correct in the same sense, two correct in a different sense and two deliberately wrong. These controlled histories isolate prompt behavior. The experiment did not test retrieval or Library save.

Bilingual AI grading required the whole current passage, all facts and the exact emphasized phrase, allowing an absent outer paragraph wrapper only in the content grade. Hy 1.8B went from 2/8 to 5/8 (three fixes, zero whole-passage regressions). One baseline already omitted “today”; its candidate restored “today” but changed the lending bank to a bench. Hy 7B went from 3/8 to 7/8 (five fixes, one regression: the same bank became a bench). Both models recovered the transit pass and ferry. Supplying a wrong French school-vehicle translation still left 1.8B saying “car,” while 7B produced “bus.” Baseline and candidate were graded against the source, not against agreement with the hint.

When the raw output also had to retain the paragraph wrapper and marker, 1.8B went from 2/8 to 1/8. Its candidate frequently dropped the wrapper and once leaked a marker into the visible text. The 7B counts stayed 3/8 and 7/8. Keep automatic hints disabled. A further trial should use actual earlier generated passages, challenge changes of sense, and grade the draft after production recovery and reopen.

#### Earlier wording from Hy’s own finalized draft

Eight new two-paragraph HTML documents crossed language (Spanish/French) with stable or changed word sense. The catalog-pinned Hy 7B Q4_K_M ran on CPU with native sampling. Each arm imported the same source into an isolated Library, translated both paragraphs through the single-slot renderer and its normal automatic recovery callback, saved once and reopened. Only the experimental arm supplied the earlier source sentence and Hy’s own finalized English to the second paragraph. The harness verified identical first paragraphs across arms, preservation of text and emphasis on reopen, and an unchanged source. All 16 drafts saved in English with no natural retries.

Bilingual AI review of the reopened second paragraphs with arm labels hidden found one meaning fix (*bac*, ferry) and one meaning regression (*pièce*, room to coin). Spanish passed 4/4 in each arm and French passed 3/4 in each. Stable senses improved from 3/4 to 4/4; changed senses fell from 4/4 to 3/4. Requiring the exact emphasized English phrase as well gave 6/8 baseline versus 7/8 with history: the baseline emphasized “room” instead of “the room.” This combined grade hides the new material error in the contextual arm. Neither arm repaired the earlier paragraph that translated station luggage storage as a concierge, leaving 6/8 complete documents correct in meaning under each policy. [Saved drafts and grades](../src-tauri/tests/fixtures/translation/generated-term-history-grades.json)

A separate French control forced an invalid first attempt on the second paragraph in both arms. Actual model recovery ran once per arm, saved English with the intended bold span and reopened it. Baseline wrote “the baccalaureate”; history wrote “the ferry.” This repeats the same passage and adds no independent quality win. Keep the baseline. These synthetic short HTML documents do not estimate real-world error rates.

To replay, set PAPERCUT_HY_TEST_MODEL to the pinned 7B GGUF and run the ignored native library tests named `compare_generated_term_history` and `recover_generated_term_history_control` individually with the same Cargo flags as the archive/ferry replay above.

#### Can source context identify when earlier wording still applies?

Twelve fresh two-paragraph HTML documents balanced Spanish and French, with three stable and three changed senses in each language. The recurring word and its two occurrences were supplied to the detector. Compare the cosine similarity of the word's mean subword vectors in each full source paragraph, using hidden layer 8 of the locally cached cased multilingual BERT encoder (weights SHA-256 `876f584f15ebf14887dec17539c114bb99a032e96b9e72507a51c41e205337fc`). All 40 calibration and trial source sequences matched the reference WordPiece tokenizer. On the preceding eight examples, the cutoff was the midpoint between the highest changed-sense score and the next higher stable-sense score (0.750047). Freeze this cutoff before scoring or grading the fresh outputs.

Allow history above the cutoff. All six stable senses qualified, but so did four of six changed senses. Spanish *muelle* (dock to clock spring) and French *plateau* (tray to landform) were the only changes that blocked reuse. English “glass” served both French senses of *verre*, so a detection miss need not damage the translation. Conversely the earlier bike-rental sentence helped translate *casques* as helmets even though the selected recurring term was *agence*.

The ignored native test `compare_fresh_word_senses` reused the catalog-pinned CPU Hy 7B import, recovery, save and reopen harness. Both arms ran for every source. The selective policy took the reopened history arm only when the source gate allowed it. Arm-masked bilingual AI grading required all later facts, an English equivalent specific enough to identify the referent, and the appropriate emphasis. “Boat” for ferry failed specificity, as did leaving “bac” untranslated. Of 12 later passages, baseline passed 8, selective reuse 7 and unconditional reuse 7. Selective reuse fixed one French paragraph and regressed one in each language. All 24 drafts reopened with text and emphasis intact, without retained originals or retries. The result concerns this small balanced panel with known target words. Keep runtime reuse disabled. [Scores, decisions and reopened drafts](../src-tauri/tests/fixtures/translation/selective-term-history-grades.json)

### Comparisons and editorial corrections on fresh controls

Catalog-verified Hy-MT3 7B Q4_K_M, Intel Vulkan, one passage at a time. Run the ignored release test `grade_editorial_comparisons` with `PAPERCUT_HY_TEST_MODEL`. It imports two six-paragraph synthetic HTML files, runs normal recovery, saves once per file and reads back the stored drafts. Bilingual AI grading checks the polarity of each proposition, corrected referent, scope of the strike and other emphasis, then the surrounding sentence. All 12 passed the targeted checks. Two merit broader wording review. Short synthetic controls do not estimate document-level accuracy.

| Control | Reopened English | Grade |
| --- | --- | --- |
| ES 1 | The plan is not the building, just as the score is not the concert. The guide asked them to keep both documents. | Pass. Both equivalences denied. |
| ES 2 | Neither the fog erased the signal nor the wind bent the pole. In contrast, the hail did break the glass of the booth. | Pass. Both effects denied and hail damage affirmed. Stilted coordination. |
| ES 3 | The second tunnel is no wider than the first, although both accommodate trucks. No one measured the height. | Pass. Width inequality preserved. |
| ES 4 | Before the test, the operator turned the ~~old~~ **new** check valve. The inlet valve became closed. | Review. Both adjectives modify valve and the strike is correct. Check valve is more specific than return valve and became closed suggests a transition. |
| ES 5 | In the card, "a ~~vegetal~~ mineral sample" appears. Without the word "sample," the label would refer to something else. | Pass. Sample survives the adjective reordering. Vegetal is stilted. |
| ES 6 | Two boxes were lent out: the ~~red~~ blue one went to the workshop and the green one to the archive. The next day, both were returned. | Pass. The two boxes remain distinct through English one. |
| FR 1 | A key is not a lock, just as a ticket is not the journey. The conductor returned the ticket to its owner. | Pass. Both equivalences denied. |
| FR 2 | The witness did not see the boat any more than the guard heard the bell. Both remained at their posts. | Pass. Any more than carries the negation through the second clause. |
| FR 3 | The small pump does not deliver less water than the large one. However, it makes less noise. | Pass. Delivery is at least equal while noise is lower. |
| FR 4 | The technician replaced the ~~first~~ *last* joint of the pipe. The metal clamp remained in place. | Review terminology. The corrected ordinal still modifies a pipe component. Joint can suggest a connection where seal or gasket may be intended. |
| FR 5 | The committee adopted this ~~provisional~~ final view prior to the vote. This decision does not alter the schedule. | Pass. View preserves point de vue; only provisional is struck. |
| FR 6 | Of the two lamps, the ~~round~~ square one illuminates the threshold, while the other illuminates the courtyard. Both remain on. | Pass. One and the other correctly distinguish the lamps. |

### Matched quotation follow-up

The same test now runs the six original assertions and six longer quotation variants per language in one session. Both saved documents reopened with all twelve paragraphs in English. The short-arm targeted grade remained 12 passes. Among the twelve longer variants, eight preserved the targeted meaning, three failed and one needs review for an extra implication. All six marked corrections retained the intended referent and emphasis in both arms. The longer variants add a quotation frame and an intervening clause together, so this run cannot separate their effects. The table grades the reopened long arm by its matching short-arm number above.

| Pair | Reopened long passage | Bilingual AI grade |
| --- | --- | --- |
| ES 1 | The conservative read aloud what the guide had written at the end of the visit: "The plan is not the building, just as the score is not—the score, even though it bears in the margin the names of all the musicians who performed that afternoon—is the concert." The guide asked them to keep both pieces of paper. In the copy intended for the archive, even the date that someone had written in pencil was retained. | Fail. The score/concert comparison breaks off and restarts with an affirmative verb. The museum speaker also becomes “the conservative”. |
| ES 2 | In the minutes, this observation by the guard was recorded: "Neither the fog nor the wind erased the sign; the wind blew all night from the river side and tore off several branches from the only nearby tree, bending the pole. However, the hail did break the glass of the shed." The expert photographed the three objects separately before handing over the keys. | Fail. The wind now bends the pole and is newly associated with erasing the sign. The hail clause survives. |
| ES 3 | The report includes this warning: "The second tunnel is not, despite what it appears in the photograph taken from the service road, wider than the first, although both accommodate trucks. No one measured the height." The commission requested keeping the image as an illustration and using the measurements from the table to prepare for the next visit. | Pass. The width inequality, camera caveat and unmeasured height survive. |
| ES 4 | The supervisor copied the statement into his notebook: "Before the test, the operator turned the ~~old~~ **new** check valve, which the supplier had shipped in the same box as the spare pressure gauge. The inlet valve remained closed." The attached drawing shows the two parts from the hallway, just as the person taking notes saw them. | Pass on the correction. The pre-existing narrower “check valve” reading persists. “Remained closed” improves the inlet-valve wording. |
| ES 5 | The director stated the following for the person in charge of the catalog: "The card shows 'a ~~plant~~ mineral sample', although the cabinet in which it is stored also contains dried leaves. Without the word 'sample', the label would refer to something else." She then asked that the correction remain visible to anyone comparing the card with the loan record. | Pass. Both the sample and the request to keep the correction visible survive. |
| ES 6 | The inventory reproduces the supervisor's note: "Two boxes were lent out: the ~~red~~ blue one, which still had the ribbon from last year's exhibition, went to the workshop, and the green one went to the archive. The next day, both were returned." When closing the record, the assistant also counted the envelopes that had remained on the lower shelf. | Pass. Colors, destinations, returns and ribbon remain attached to the right objects. |
| FR 1 | The supervisor reread this sentence from the notebook in front of the visitors: "A key is not a lock, just as a ticket, even if the name of each station where the train must stop appears in full letters on it, is not the journey." The conductor returned the ticket to its owner. She placed it along with the receipts from the previous trip. | Pass. Both equivalences remain denied across the station-list aside. |
| FR 2 | The report cites the night report: "The witness did not see the boat any more than the guard; yet the guard, who was seated near the open window overlooking the square, did not hear the bell. Both remained at their posts." The secretary recorded their statements on two separate sheets of paper and dated them on the same day. | Review. Both denials appear, but “any more than the guard” also implies the guard did not see the boat. That comparison is absent in French. |
| FR 3 | During the meeting, the female mechanic read her conclusion: "The small pump does not deliver flow, even when both devices are run for the entire duration of the inspection, delivering less water than the large one. However, it makes less noise." The readings are contained in the notebook left on the table near the door. | Fail. The lower bound on delivered water becomes “does not deliver flow … delivering less water”. The noise comparison survives. |
| FR 4 | In the register, one can read this clarification from the head of the department: "The technician replaced the ~~first~~ *last* joint of the pipe, the one whose number had been copied onto the form handed to the evening team. The metal collar remained in place." The sketch on the back locates the pipe relative to the door of the room. | Pass on the correction. The same ambiguous “joint” remains. The ordinal and the part number still refer to the pipe component. |
| FR 5 | The clerk read the note that was to accompany the minutes: "The committee adopted this ~~provisional~~ final view, whose wording had been discussed at the previous meeting, prior to the vote. This decision does not alter the schedule." The invitations already sent to the members therefore remain valid for next month's meeting. | Pass. The view, its final status, timing of adoption and unchanged calendar survive. |
| FR 6 | The note handed to the caretaker contains this observation: "Of the two lamps, the ~~round~~ square one, whose bracket was repainted during last week's work, illuminates the threshold, while the other illuminates the courtyard. Both remain on." A copy of the drawing indicating their location has been placed next to the electrical panel. | Pass. The square lamp still lights the threshold, the bracket belongs to it, and both lamps remain on. |

### Targeted negation retry

Run the ignored test `grade_negation_retry` with the same model and fixtures as `grade_editorial_comparisons`. Generate a second translation from each source using one fixed instruction about actors, negation and comparative bounds, then save and reopen. Applying it to all controls tests collateral damage if a selector fires unnecessarily. No live selector was tested. Both arms saved 24 English passages. The source-directed retry restored one of the four suspect assertions (Spanish score/concert), with zero reversals among the twenty previously passing targeted assertions. It still mistranslated the curator in that repaired passage. Whole-passage comparison found two new material losses on controls: Spanish short boxes changed a loan to an assignment, and French long lamps lost the final sentence locating a drawing. The Spanish long valve improved from “check valve” to “return valve”. All twelve editorial controls kept the intended corrected referent and emphasis. Keep the baseline. This small retrospective panel was AI-graded.

| Case | Reopened retry | Paired finding |
| --- | --- | --- |
| ES 7 | The conservative woman read aloud what the guide had written at the end of the visit: "The plan is not the building, just as the score is not the concert, although it bears in the margin the names of all the musicians who performed that afternoon." The guide asked that both pieces of paper be kept. On the copy intended for the archive, even the date that someone had written in pencil was retained. | Comparison fixed; occupation still wrong. |
| ES 8 | In the report, this observation by the watchman was recorded: "Neither the fog nor the wind erased the sign; the wind blew all night from the river side and tore off several branches from the only nearby tree, bending the pole. However, the hail did break the glass of the shed." The expert photographed the three objects separately before handing over the keys. | Still says the wind bent the pole. |
| FR 8 | The report quotes the night report: "The witness did not see the boat any more than the guard; however, the guard, who was stationed near the open window overlooking the square, did not hear the bell. Both remained at their posts." The secretary recorded their statements on two separate sheets of paper and dated them on the same day. | Still implies an extra observer of the boat. |
| FR 9 | During the meeting, the female mechanic read her conclusion: "The small pump does not deliver flow, even when both devices are left running for the entire duration of the inspection, delivering less water than the large one. On the other hand, it makes less noise." The readings are in the notebook that remained on the table near the door. | Still changes the lower bound. |
| ES 6 | Two boxes were assigned: the red blue one went to the workshop and the green one to the archive. The next day, both were returned. | New loss of loan meaning. |
| FR 12 | The note handed to the caretaker contains this observation: "Of the two lamps, the round square one, whose bracket was repainted during last week's work, illuminates the threshold, while the other illuminates the courtyard. Both remain on." | New omission after the closing quotation. |
