# Offline Translation

Desktop document translation updated on 2026-12-04. The [experiment history](offline-translation-experiment-history.md) records the model comparisons and release decisions.

## Save an English document with Hy-MT3

Run `npm run desktop` on `feature/offline-translation` and launch the built app.
In **Translation → Translation Setup**, install **Hy-MT3 7B Q4_K_M** (5.15 GB).
Open a Spanish or French HTML article or EPUB in the Library. Choose **Translate
document** in the reader toolbar, choose the source language, then
start translation. Open the saved English draft under **Translated Documents**
or in the Library. The reader identifies the draft and offers **View Original**
when the source is still in your Library. To compare a passage, click its paragraph
or select its text, then choose **View Original** in the floating reader controls.
With no visible selection or clicked paragraph, the reader uses the first visible
passage. If it cannot locate the corresponding block, it opens the source at the
beginning. Choose **Return to English Draft** to resume at the paragraph you
left, even if you scrolled elsewhere in the original. The return button appears
when you open the original from its draft. This also works with previously saved drafts. A partial draft shows how many
passages remain in the source language, including after reopening the app
and after automatic recovery has exhausted its attempts.

Before starting, check the device and passage count on the Translation tab.
Open **Translation Setup → Advanced** to change them. Hardware acceleration
is on by default and selects a supported GPU when available. Turn it off to
use the CPU. One passage at a time is the default. On Linux integrated Vulkan
graphics, you can allow up to two passages when memory permits. Choices are
saved for subsequent jobs. During translation the progress panel names the
device used by the loaded model. Removing the model in
**Translation Setup** frees its storage. Saved English documents remain readable
in the Library.

The pre-job summary uses the translation runtime's device selection without
loading the model weights. The summary stays next to **Run Translation** so
you can check it without opening Setup. **Advanced** holds the controls that
change it. See Nielsen Norman Group on [visibility of system status](https://www.nngroup.com/articles/visibility-system-status/)
and [progressive disclosure](https://www.nngroup.com/articles/progressive-disclosure/).

During download, the byte counter shows the amount received and the total size.
The setup dialog can be closed while the download continues. Papercut verifies
the model before announcing installation. During translation, the job card
shows the document title, progress, device and Cancel action. Cancelling during
generation discards the unfinished draft. The source stays available for a retry.

Open **View Live Draft** to start reading while translation continues. Completed
passages appear in document order in a scrollable reader. You can read at your
own pace. A spinner and the current job status stay visible above the text
while you scroll. New paragraphs appear below without moving your place. Passages kept
in the original language have a visible label.
The progress bar counts processed blocks. The job separately reports source
fragments that were kept outside those blocks.

If you leave the live draft open until the job finishes, Papercut opens the
saved draft at your reading position. Closing the reader returns you to the
job, which continues in the background. Cancelling discards the live draft. Papercut saves the document once, after processing finishes.

Papercut loads the weights once per job. By default each passage gets its own
inference context. The saved copy reconstructs validated inline markers with source-owned
links and formatting. Unsupported passages and drafts that fail the marker checks
keep their source text and formatting under a visible language label. Completion
shows **Partial English draft saved** when the saved document includes original
passages. Coverage counts accepted English drafts and retained source passages.
Unindexed visible text is also counted as retained. A model or storage failure
stops the job.

In the English reader, the words on a web link can change while its destination
stays the same. Clicking it shows **Open External Link?** with the address.
Footnote links jump within the reader. If local HTML supplies only a relative
web address, import can leave a readable label with no destination. Ordinary
labels like these translate as prose, including any supported emphasis inside
them. Papercut preserves the imported file for export. When exported HTML is
opened in a browser, the browser handles link clicks.

For a footnote with a single, clearly marked return arrow at the start or end,
Papercut translates the prose and reattaches the original return link. The
model never receives that arrow or its destination. Ambiguous or unsupported
backlinks retain their source passage. For new jobs, each retained range in
the saved HTML carries a bounded reason code in `data-papercut-retention-reason`.
The reason distinguishes unsupported source or protected destinations, generation
limits or timeouts, unusable output, and reference or formatting failures.

### What a complete draft tells you

The English draft reader includes a short reminder that machine translation can
change who did what. The notice names the model recorded for that draft. **View Original** opens the corresponding source passage
when it is available. Older drafts show the same guidance when reopened.
Search and reading aloud use the document text. Exported English review copies
include the notice. Individual pronouns have no verified error signal. Partial drafts show the number of passages delivered out of the total when
both counts were saved. Older copies with only the retained count still show
that count. Each passage counts once regardless of length. The
[narrative recovery trial](offline-translation-narrative-recovery.md) grades
what happened when the research pipeline relaxed emphasis after a refusal.

A count of zero retained passages means every counted passage was saved in
English. For example, all seven blocks of the published Spanish evacuation
article were delivered. The italic volcano quotation preserved both the alert
level and the timeframe, but the opening paragraph translated *han pedido*
(“have requested”) as “have ordered.” A material meaning error can pass the
formatting and completeness checks. In the French watering restrictions,
the alternate days, 8 p.m. cutoff and permit exception all survived.

In the twelve-passage published-reference panel, eleven passages were saved in
English and eight passed the meaning and formatting review. One Spanish news
paragraph stayed visibly labeled in Spanish with *shengnü* still in italics.
The saved reason was an invalid draft. These small, AI-graded samples illustrate
outcomes a reader can encounter. See the [published article grades](offline-translation-experiment-history.md#published-article-acceptance-on-consequential-wording-december-4-2026)
and the [twelve rendered passages](../src-tauri/tests/fixtures/translation/published-reference/desktop-grades.json).

See the [packaged controls, seed, precision and emphasis trials](offline-translation-seed-trial.md) for the next paired comparison.

The [four-document packaged trial](offline-translation-published-release.md#four-unseen-documents-after-formatting-review-recovery) grades saved technical articles and literary chapters for English coverage, omissions, meaning and emphasis.

The [longer published-document release check](offline-translation-published-release.md) grades saved GNU articles and EPUB chapters against their source and English editions. Plain inline citations retain their original HTML tag in the saved draft after their italic markers pass validation.

### Automatic passage recovery

A new desktop job first tries each whole paragraph. Hy counts the marked-up
prompt before inference. Its 8,192-token context reserves 1,024 tokens for
output, so a prompt above 7,168 tokens skips whole-paragraph generation.
An admitted prompt can still reach the output cap before Hy finishes.

When a paragraph hits either token limit or fails an eligible draft, formatting
or reference check, the same job automatically tries smaller groups of complete sentences, up to 12 groups per paragraph. The usual
group limit is 140 words. If a group has no safe internal cut, one group
of 141–190 words may stay intact. Papercut checks its actual Hy prompt,
including markup and instructions, before sending any group for translation.
The generator checks the prompt budget for each remaining group before inference.
If bold or italics continue into the next sentence, Papercut looks for a
boundary outside the emphasized span. If no valid grouping preserves it, the
job can try the formatting-review fallback described below. A complete, capitalized sentence in
parentheses can begin a group, as in “La boutique ouvre. (Le pain arrive.)”.
The punctuation must close the sentence inside the parentheses. A lowercase
aside or a parenthesized name alone supplies no such boundary.
Papercut keeps links together, validates each group, and
replaces the original paragraph only when every group passes. Already accepted
English passages never enter the model again. Word counts guide splitting;
the model still enforces its input and output token limits on each group.
Protected source structures,
device failures, and generation timeouts do not trigger sentence recovery.

If exact recovery fails on an eligible paragraph, Papercut can try again with
plain bold and italic wrappers removed. It works on a temporary copy, checks
that removing those wrappers left the source text intact, and applies the
usual group checks. All groups must succeed. Link destinations and numeric
note labels must still match. A success counts as one English passage and
appears in a bordered **Formatting Needs Review** card with **View Original**
when the source is available. A refusal keeps the whole formatted original.
Cancellation still happens before the single final document save.

The progress card shows when recovery is generating smaller sections. It
counts each paragraph once, after its final outcome. Cancel discards work
before the single save. A job with zero accepted passages reports failure
and leaves the original available. A partial result shows the retained count.

Rerunning the same translation can replace the saved draft at its existing
Library URL. When the saved reader fingerprint matches the source and the
previous job recorded more accepted passages, Papercut rejects the replacement
and tells the user it kept the previous draft. The comparison happens inside
the save transaction so the reader, search index and metadata stay together.
Equal coverage can still replace the draft. A changed source or an older save
without comparable counts and a fingerprint follows the usual save path.
Passage counts measure coverage only; they cannot rank two English wordings.

Older partial translations with recorded retry candidates still offer
**Retry Originals**. The saved retry verifies the source fingerprint and
retained markup, then updates the same English copy. Cancellation, errors
or an exhausted retry preserve that copy. New jobs already attempt this
strategy and do not offer it again. For a retry-eligible older save, an
`invalid-draft` paragraph without a usable split can be generated once as
a whole, up to 190 words and only if its actual prompt fits. Older saves store
the original passage and the refusal reason, so recovery requires inference.

### Benchmarking a split before generation

The ignored native test `compare_early_split` runs the same input whole and
as safe sentence groups on one loaded Hy-MT3. Set `PAPERCUT_HY_TEST_MODEL`,
`PAPERCUT_HY_TEST_LANGUAGE` and `PAPERCUT_TEST_TOKEN_COUNTS=1`. Supply reader
paragraphs on stdin, or leave stdin empty for the built-in meaning and emphasis
control. Only the built-in control prints English. The measured times exclude
model loading. If the whole attempt hits its output cap, automatic recovery
incurs both times. Splitting early incurs just the group time.

On the Core Ultra 5 325 Intel Vulkan GPU, one run per arm gave the following
results. The chapter controls combine previously benchmarked public-domain
chapter paragraphs. Generate the two bulletin inputs with
`python3 scripts/experiments/early_split_bulletins.py es` or the same command
with `fr`, and pipe them into the native test binary. Each bulletin pair has identical wording within its
language. The marked version emphasizes a weekday and an item on every line.

| Control | Whole prompt tokens | Whole attempt | Early groups |
| --- | ---: | --- | --- |
| Spanish meaning control | 176 | 6.4 s, accepted | 7.6 s, accepted |
| French meaning control | 178 | 6.9 s, accepted | 6.8 s, accepted |
| Spanish chapter | 474 | 25.4 s, accepted | 38.0 s, accepted |
| French chapter | 791 | 41.5 s, accepted | 43.4 s, accepted |
| Spanish plain bulletin, 400 words | 810 | 61.7 s, accepted | 54.9 s, accepted |
| Spanish marked bulletin, 400 words | 1,784 | 89.7 s, output limit | 120.7 s, accepted |
| French plain bulletin, 520 words | 1,034 | 53.0 s, accepted | 56.0 s, accepted |
| French marked bulletin, 520 words | 1,952 | 92.0 s, output limit | 71.3 s, missing marker |

The two meaning controls kept the request for **three** and delivery of *only
two* under both strategies. English “her sister” assigns a gender to Camille
that the French possessive alone does not specify. Structural acceptance in
the table establishes that the draft passed the restoration checks.

Routing prompts above 1,024 input tokens straight to groups would have
caught both capped attempts and split one whole-paragraph success. It would
have saved about 90 seconds on each capped attempt. Only the Spanish marked
bulletin produced an accepted recovery. An earlier set of 41 Spanish/French
whole-passage runs had no output-cap hits and no prompt above 495 tokens.
These samples do not establish a threshold for ordinary articles or books.
Keep predictive splitting experimental and use automatic recovery after a
measured failure. On a held-out benchmark, count unnecessary splits and review
the accepted English alongside recovered coverage and elapsed time.

For diagnosis, the native test `replay_sentence_recovery` reads UTF-8 reader
HTML from standard input and reports the number of groups attempted and the
first failing check per paragraph. For example, `format-missing-marker` means
the draft omitted an expected mark. `format-marker-parent` means it changed
the nesting. `format-source-word-boundary` means the original markup divides a
word in a way the validator cannot verify. Neither a passing marker check nor
a refusal code measures how accurately Hy translated the prose.

Run the native replay with `--ignored --nocapture` to see a `draft_check`
on stderr when the markup validator rejects an unreadable draft. For example,
`xml-malformed-entity` identifies a malformed character reference and
`xml-mismatched-tags` identifies mismatched opening and closing tags.
The codes contain no passage text, model output, attribute values or raw
parser messages. A missing closing quote on an attribute yields
`xml-unclosed-attribute-value`. The validator cannot establish where its value
ends. Retaining the source keeps the original emphasis and links intact.
The saved document continues to use the stable refusal
reason `invalid-draft`.

The ignored native test `compare_compact_markers` compares the usual quoted
marker IDs with numbered tag names such as `<em0>only</em0>`. It uses the same
source, sentence groups, Hy weights and generation settings for both arms.
The compact output must parse with matching opening and closing IDs before
expansion. The normal validator then checks identity, nesting, coverage and
protected content before reconstructing source-owned elements.

Supply UTF-8 reader HTML on stdin and set `PAPERCUT_HY_TEST_MODEL`,
`PAPERCUT_HY_TEST_LANGUAGE` and `PAPERCUT_TEST_QWEN3_REVIEW_MODEL`.
The diagnostic continues past a refused group so the local reviewer can
assess the wording across the paragraph. It prints only timings, counts,
refusal codes and grades. A single failed group disqualifies the paragraph.
A literal same-style phrase match corroborates wording; exact semantic
emphasis still requires checking which English words carry the source emphasis.
The compact format is confined to the test binary.

The ignored `compare_grammar_and_alignment` benchmark tests two other
routes on those same groups:

- **Constrained generation** uses the grammar sampler in the existing
  llama.cpp binding. Each group has its own grammar requiring its source
  tags, IDs and nesting in their original order, with variable English
  prose between tags. A completed output can still move emphasis to the
  wrong English words. Reaching the output cap still discards the draft.
  [llama.cpp grammar documentation](https://github.com/ggml-org/llama.cpp/blob/master/grammars/README.md)
- **Word alignment** gives Hy the plain text, then uses SimAlign 0.4 with
  local multilingual BERT on CPU to project source marks onto the English.
  A span needs a contiguous target range and alignment for every source
  token in the span. A target token shared with outside source words
  disqualifies the span. The regular validator checks the reconstructed
  paragraph. Set `PAPERCUT_TEST_ALIGNMENT_PYTHON` to a separate Python
  environment with SimAlign, PyTorch and Transformers, and
  `PAPERCUT_TEST_ALIGNMENT_MODEL` to a local copy of
  `google-bert/bert-base-multilingual-cased`. The worker uses offline mode.
  [SimAlign](https://github.com/cisnlp/simalign)

Run the benchmarks serially on shared-memory graphics. The alignment arm
holds Hy and a CPU encoder concurrently. It closes the worker and releases Hy
before loading the reviewer. Judge controls include a known meaning error and
an emphasis shift from a quantity to its noun. A reviewer that accepts the
shift cannot certify exact emphasis.

Keep all three routes experimental. Compact IDs remove attribute quotes
but still permit malformed markup or missing IDs. A fixed-order grammar
can require a tag while leaving it empty or attaching it to different words.
Conservative alignment can abstain even when the English prose is usable.

For a grammar draft that passes restoration, `grade_grammar_span_scope`
compares each marked source expression to the English expression at the same
position and style. This pairing is specific to the fixed-order grammar.
The reviewer must accept equivalent expressions and reject both a shifted
quantity and a dropped modifier before its scope grades are reported.

#### Public controls for exact English emphasis

The ignored native test `benchmark_public_gold_scope` runs twelve authored
controls (six per language) with the same local Hy weights. It compares the
desktop sampler, fixed-order grammar and adjacent-pair grammar. Set
`PAPERCUT_HY_TEST_MODEL` to the GGUF path and run the test with
`--ignored --nocapture`. It prints the built-in English drafts for review.
The expected ranges are fixed before generation. The scorer checks whole
phrases, style and repeated-word occurrence, and accepts reordered English
ranges. A separate negative control injects an empty marker and verifies
that the restoration path refuses it.

The adjacent-pair trial keeps each marker's ID, style and parent. Two leaf
emphasis siblings separated only by whitespace may appear in either order.
It consumes disjoint pairs in longer runs. Links, punctuation between spans
and nested elements keep their positions relative to the pair. Where a mark
contains source words directly, the grammar requires at least one English
letter or digit (including Latin-1 accented letters). A parent containing
only a nested mark does not acquire an extra word requirement. This enforces
the presence of text; its placement and translation still need grading.

On the Core Ultra 5 325 Intel Vulkan GPU, all three arms returned identical
English and formatting on each of the twelve controls.

| Public controls, Hy-MT3 7B | Desktop | Fixed order | Adjacent pairs |
| --- | ---: | ---: | ---: |
| Structurally accepted | 12/12 | 12/12 | 12/12 |
| Exact English emphasis, Spanish | 5/6 | 5/6 | 5/6 |
| Exact English emphasis, French | 6/6 | 6/6 | 6/6 |
| Idiomatic adjective-first order on the four color cases | 0/4 | 0/4 | 0/4 |
| Median generation and restoration time per control | 3.43 s | 3.83 s | 3.84 s |

The four fresh controls used “green key,” “white flag” and two translations
of “at least three.” All four preserved the complete marked expressions.
Hy kept source order in every color case, producing “door red,” “bridge red,”
“key green” and “flag white.” The Spanish key draft also supplied “he” where
the source left the subject implicit. The original scope error persisted:
Spanish *solo dos* became “only *two*.” The other quantity controls conveyed
the intended amounts and marked the full modifier. Timings are descriptive
(one generation per case and arm, desktop first).

A separate llama.cpp grammar-validator check on the generated paired rule
accepted both span orders and an accented word, and rejected an empty span,
whitespace alone, punctuation alone, an escaped ampersand alone and a duplicated
ID. Keep the grammar experimental. Permitting reordering removed a structural
restriction without changing Hy’s wording. These short controls all passed the
desktop structural checks, so they cannot measure recovery on refused passages.

#### Prompt-only comparison

The ignored native test `benchmark_scope_prompt` uses the desktop sampler
and restoration path for both prompts. The candidate replaces the exact
structure instruction with permission to move sibling emphasis into natural
English order and an instruction to retain the full marked expression,
including limiting modifiers. IDs and parent relationships remain protected.

Run with `PAPERCUT_HY_TEST_MODEL` and `--ignored --nocapture` to review the
public drafts. The test pairs the twelve existing controls with six new
held-out cases covering color adjectives, limiting quantities and polarity
or repeated words. The English ranges are specified before generation.
Each arm uses a fresh inference context. The first arm alternates by passage.

On the Core Ultra 5 325 Intel Vulkan GPU, the candidate fixed neither
targeted error. Both prompts passed structural restoration on all 18 controls.

| Paired Hy-MT3 7B controls | Desktop prompt | Candidate prompt |
| --- | ---: | ---: |
| Exact emphasis on existing controls | 11/12 | 11/12 |
| Exact emphasis on held-out controls | 5/6 | 5/6 |
| Idiomatic adjective-first order | 0/6 | 0/6 |
| Median generation and restoration time per control | 3.23 s | 2.98 s |

Both prompts rendered Spanish *solo dos* as “only *two*” and
**como máximo cuatro** as “A maximum of **four**.” Both kept the quantity
and limit in the sentence, but moved the emphasis off the limiting words.
The held-out French **à peine cinq** retained its full emphasis as
**barely five**. Both preserved the Spanish negation and marked the second
French “no” correctly. All six color cases kept the styles on the right
words but read in source order, including “notebook black” and “lamp yellow.”
Both inferred “he” for Spanish *guardó*, whose subject is unspecified.

Keep the desktop prompt. These short authored controls had one measured
generation per arm in the completed run. They establish neither a sustained
speed advantage nor a document-wide accuracy rate.

#### Plain English followed by emphasis alignment

The ignored native test `benchmark_plain_alignment_scope` sends the visible
text of each of the same 18 public controls to Hy in a single paragraph tag.
It prints the English before alignment, unloads Hy, then passes those drafts
to the existing offline SimAlign worker. Each proposed placement goes through
desktop restoration and the same exact-range and repeated-word checks. Run
with the same GGUF, Python and alignment checkpoint variables described above
and `--ignored --nocapture`.

| Same 18 public passages | Desktop tagged input (previous run) | Plain input + SimAlign |
| --- | ---: | ---: |
| Adjective before noun in the six color drafts, before restoration | 0/6 | 6/6 |
| Delivered passages with exact emphasis | 16 | 15 |
| Delivered passages with misplaced or incomplete emphasis | 2 | 0 |
| Abstained | 0 | 3 |

On the Core Ultra 5 325, Hy-MT3 7B generated on Intel Vulkan and SimAlign
ran on CPU. The complete benchmark took 33.73 s in one run. Exact placements
were 7/9 Spanish and 8/9 French. Both repeated-word controls picked the
correct occurrence. Spanish *solo dos* became *only two*, recovering the
modifier. The three abstentions were Spanish “green key” and “a maximum of
four,” and French “barely five.” The latter two plain drafts conveyed the
quantity correctly. The plain “green key” draft also inferred a male subject
and used “saved” for putting away a physical key. French “Red Bridge”
introduced proper-name capitalization in a delivered draft.

Keep this route experimental. It improved word order and corrected one known
emphasis error, but delivered fewer exactly formatted passages overall.
These authored sentences do not establish the error rate on document prose.
#### Alignment refusal replay

On the same English drafts, SimAlign's iterative matcher (IterMax) supplied
missing links. The experimental fallback keeps a successful intersection
alignment and consults IterMax only for a refused passage. Both use the same
embeddings and the original contiguous-range and exclusivity checks. The
experiment does not interpolate unaligned words.

| Method, 18 public controls | Exact | Misplaced or overextended | Refused |
| --- | ---: | ---: | ---: |
| Intersection | 15 | 0 | 3 |
| IterMax alone | 16 | 1 | 1 |
| Intersection, then IterMax on refusal | 17 | 0 | 1 |

- Spanish *llave* had no target link under intersection. IterMax linked it to
  “key” and both styles landed correctly. The draft still said “He saved”
  for putting away a key, so this is a formatting recovery only.
- French *à peine cinq* had links for *peine* and *cinq*. IterMax also linked
  *à* to “barely,” completing **barely five**.
- Spanish *como máximo cuatro* still lacked a link for *como*. IterMax linked
  English “of” to the outside noun *visitas*. Filling the gap would override
  conflicting evidence.
- IterMax alone widened French *au moins trois* to *for at least three*.
  Strict-first kept the narrower, correct span.

Four fresh fixed-English controls isolate placement from generation. Strict
placement passed three and declined “barely three.” Fallback passed all four,
including the second occurrence of “two,” a negation outside the mark and
adjacent styles that switch order. Run `benchmark_plain_alignment_scope` and
`fallback_alignment_keeps_public_control_ranges` with the existing model
paths and `PAPERCUT_TEST_ALIGNMENT_METHOD=fallback`. Set the method to
`itermax` for the dense-only comparison on the 18. The native fallback
replay took 37.02 seconds including model loads. Keep the fallback experimental
on the basis of the longer document trial below.

#### Lessons from LibreTranslate

BigIron AI compared local engines against human references. On 100 English-to-French
news sentences, LibreTranslate scored 62.0 chrF versus 63.1 for a 27B LLM and
57.5 for a 3B LLM. LibreTranslate took 47 seconds versus 544 seconds for the
3B on comparable four-core CPUs. Those numbers support testing a small,
language-pair-specific engine. Papercut needs Spanish and French **into**
English, and chrF measures reference-text similarity. Exact emphasis needs a
separate check. The author's Markdown test also showed why providing explicit
HTML matters for protecting code and links. [Video](https://youtu.be/RTKO_NkErPI)
and [benchmark and methodology](https://www.bigiron.cc/guides/translating-documents-locally-llms-vs-libretranslate-and-argos-measured).

LibreTranslate routes HTML through an adapter that parses the document and
protects elements such as code and subtrees marked `translate="no"`. The
upstream Argos tag-injection routine can translate a short block and its marked
phrases separately, then search for each translated phrase in the English.
It uses the first matching substring, so a repeated word can match the wrong
occurrence. A direct comparison should score which occurrence is styled as
well as whether tags survived. [LibreTranslate API implementation](https://github.com/LibreTranslate/LibreTranslate/blob/main/libretranslate/app.py),
[HTML adapter](https://github.com/LibreTranslate/argos-translate-files/blob/main/argostranslatefiles/translatehtml.py)
and [Argos tag placement](https://github.com/argosopentech/argos-translate/blob/master/argostranslate/tags.py).

**Local Argos HTML comparison.** Argos Translate 1.11.0 ran on CPU with four
CTranslate2 intra-op threads, direct ES→EN and FR→EN packs v1.9 (both packs
credit OPUS-MT), and the LibreTranslate HTML adapter. The bundled Stanza
tokenizers were incompatible with the installed Stanza runtime. We selected
Argos's supported MiniSBD mode and cached both splitters before offline inference.

The first 18 HTML calls in an isolated repeat took 2.85 seconds in total,
including first use of each translator and excluding Python imports and setup.
All 22 outputs matched the first run. Across the same 18 controls, inspection found 18 English outputs, 18 exact
emphasis placements under the case-insensitive rubric, and 0/6 idiomatic
adjective orders. Both repeated words were marked on the correct occurrence.
Spanish *No cerraron todas las tiendas* became “They didn't close. all The
tent,” losing both the stores and the scope of negation. The key draft added
“his,” and the French bridge draft read “bridge red Stay closed.” In four
additional controls Argos again preserved the second marked quantity and the
limiting phrase, but produced “vessel blue Move” for the blue boat. These
results favor retaining Argos as a CPU comparison only. A matching styled
range can coexist with a serious meaning error in the same sentence.

#### Blind comparison on longer HTML and EPUB passages

Four newly authored fixtures in `src-tauri/tests/fixtures/translation/reader-trial`
cover an HTML article and a zipped EPUB chapter in each language. Each contains
two multi-sentence prose passages, a linked note body, nested bold/italics and
a superscript note reference. EPUB import adds two chapter headings across the
corpus. The same local Hy-MT3 7B Q4_K_M ran one passage at a time on Intel Vulkan.
The desktop arm uses the regular renderer and automatic recovery. The candidate
translates plain text, unloads Hy, projects marks with strict-first IterMax on
CPU, then passes proposals through desktop restoration. An unresolved proposal
keeps the original. Each arm ran in its own process and wrote one rendered HTML
file. This measures file import through file output, excluding UI startup,
model verification and production library/SQLite persistence.

Within each document the arms were randomly assigned A/B. An AI reviewer read
source and both rendered outputs and recorded meaning, range and note-placement
grades before revealing the key. Refusals remained visible. The rubric treats
a wrong referent, object or action as material, accepts intelligible awkward
prose for meaning, and counts a misplaced inner range even if the outer one
is correct. Each count below is per passage, including multiple styles when present.

| Outcome | Desktop | Plain English + alignment |
| --- | ---: | ---: |
| Translated reader blocks (includes 4 note bodies and 2 headings) | 14/14 | 7/14 |
| Translated multi-sentence prose passages | 8/8 | 1/8 |
| Delivered prose with exact emphasis | 7/8 | 1/8 |
| Delivered prose with both faithful meaning and exact emphasis | 5/8 | 1/8 |
| Notes referenced at the correct point in translated prose | 4/4 | 0/4 |
| Link and note destinations resolving in rendered files, including originals | 8/8 | 8/8 |
| Material meaning errors among delivered reader blocks | 4/14 | 2/7 |

On the Spanish article the desktop draft italicized “one reference desk,” where
only “reference desk” was italicized in the source. It also rendered an archive
box as a filing cabinet. In the Spanish chapter the narrative referred back
to Inés as “he.” Both paths misread the short note about consulting an archive
box as checking out at a counter and the note about a second writer's hand as
“Second-hand.” On the French sail passage the candidate delivered fluent
“the almost white sail” with the correct nested ranges. Desktop preserved both
ranges but wrote “the sail almost white.”

Across all four documents desktop took 69.71 s, then 67.51 s on repeat.
Alignment took 65.17 s, then 63.44 s. The eight repeated output files matched
their respective originals byte for byte. Both peaked at about 4.92 GiB of
sampled proportional resident memory (process tree PSS on Linux, sampled
about every 250 ms during the repeat). This includes resident mapped pages,
with shared pages apportioned, and does not measure all driver/device memory.
Loading Hy once per document and unloading it before alignment affects both
the timing and memory comparison. The candidate delivered seven fewer
translations for roughly four seconds saved across the corpus.

Keep desktop as the default. The note-context trial below revisits the two Spanish note errors.

Run the ignored native test `benchmark_unseen_document` with the model settings
above, `PAPERCUT_TEST_DOCUMENT` (input fixture), `PAPERCUT_HY_TEST_LANGUAGE`
(es/fr), `PAPERCUT_TEST_DOCUMENT_ARM` (desktop/alignment), and
`PAPERCUT_TEST_DOCUMENT_OUTPUT` (a fresh output filename). For the alignment
arm set `PAPERCUT_TEST_ALIGNMENT_METHOD=fallback` and the worker/checkpoint paths.
Use separate output files and withhold the arm key during grading.

#### Footnote context and branch decision

The ignored native test `benchmark_footnote_context` compares the current
desktop prompt with a prompt that supplies the referring sentence and asks
for the note alone. Four single-reference cases reproduce the note bodies
from the HTML and EPUB trial. Two fresh controls provide two source references
each and two provide none, in which case both arms use the desktop prompt.
References are manually identified to test the best case for retrieval. The
test uses the existing GGUF, sampler, planner and restoration checks. Run with
`PAPERCUT_HY_TEST_MODEL` and `--ignored --nocapture`.

| Source note | Desktop reading | With reference context |
| --- | --- | --- |
| Spanish archive box consultation | Checking out at a counter | Inquiring about a filing cabinet. The object and action are still wrong. |
| Spanish manuscript hand | “Second-hand uses purple ink” | “The second hand uses purple ink.” Plausible manuscript terminology, though the second writer is still implicit. |
| French street gate | “street portal” | “street entrance,” a clearer rendering |
| French register distinguishing tools from material delivered the previous day | Preserves the distinction and date, with “hardware” for material | Translates the referring sentence about the last crate and two empty crates. Omits the register and date entirely. |

All 16 drafts passed HTML restoration. The two multi-reference pairs retained
the marked phrase and the note's meaning. The two missing-reference pairs
were byte-identical. The contextual arm substituted the reference for the note
on one of six context-bearing inputs. The desktop arm did so on none. Eight
generations plus restoration took 13.97 s for desktop and 12.84 s for the
candidate on the Intel Vulkan device, excluding model load. This small run
measures the outcome of the whole prompt change and cannot isolate a timing
benefit from context. Keep context experimental.

**Branch decision.** Hy-MT3 remains the desktop engine for a reviewable local
English draft. Source-owned destinations, atomic saves, bounded recovery and
explicit source retention address document integrity. They cannot certify
semantic fidelity on accepted English. The longer-document trial delivered
faithful meaning and exact emphasis together on five of eight prose blocks.
That sample does not support a near-perfect translation claim. The tested
critic also missed most material errors at its review budget. Freeze prompt
and placement changes for the next evaluation. Use previously unseen,
rights-cleared Spanish and French passages with published human English
translations, record critical facts and source emphasis before generating,
and report meaning errors, formatting errors and refusals separately by
language and format. Published translations may use different editorial
emphasis, so assess styled ranges against the source.

If a second engine is needed after establishing that baseline, MADLAD-400
3B is a distinct text-quality comparator with a documented 1.65 GB quantized
Candle implementation. Quantization size alone does not establish speed,
meaning or markup support. Start with the same prose and only evaluate
integration if it wins on factual fidelity and local resource use.
[Model card](https://huggingface.co/google/madlad400-3b-mt)

#### Sentence and clause recovery trials

The test-only `replay_failed_marker_groups` accepts the same UTF-8 input.
It first runs ordinary recovery. If a group loses a marker, returns an
empty one or produces an unreadable draft, it tries that group once more at each safe sentence boundary.
It keeps emphasis spanning a boundary together and skips a group that has
no safe split. Each paragraph can trigger this extra round once, with at
most 12 smaller inputs. A failed sentence or cancellation discards the
staged paragraph. The replay reports extra model calls and their inference
time separately. Compare the two replays on the same device and source.

The ignored native test `compare_clause_recovery` compares whole paragraphs
with a test-only splitter that also considers whitespace after a semicolon
outside inline markup. With empty stdin it compares six built-in Spanish and
French controls and prints the English for review. With reader HTML on stdin
it runs only the split trial and prints outcomes and counts. It uses the same
weights, language environment variables, group limits and restoration checks
as the sentence replay.

On the Core Ultra 5 325 Intel GPU, Hy-MT3 7B accepted all six whole drafts
and all six split drafts. All six pairs retained the expected emphasis elements.
The two timetable controls preserved meaning, with capitalization or spacing
differences. In the other split drafts, Spanish *ella* and French *ses*
survived in English, a request for the blue box became “Bring the blue!”,
and a pronoun referring to a cup became *she*. The whole French drafts also
had limitations: “her” inferred Camille's gender, and “chipped” was less
precise than “cracked” for *fêlée*. Retain whole-sentence context for desktop
retry. Passing structural validation does not detect these errors.

The real-model French control `check_model_sentence_emphasis` injects a
missing marker into one group and lets Hy translate the smaller inputs.
On the Core Ultra 5 325 Vulkan GPU it made two sentence calls and restored
the exact intended spans in English: *apples* and **oranges**. This checks a
known translation with an induced failure. Structural validation alone
cannot confirm the intended emphasis on an unfamiliar passage.

For a completed translation, `grade_saved_pair` takes a JSON array containing
the source and saved English HTML on stdin. It uses the same local reviewer
and control checks as the recovery trial. `corroborate_saved_emphasis` accepts
the same input and reports how many marked phrases match an independent
generation with Hy in the same style. This literal check leaves synonyms
and context-dependent translations unresolved.

The ignored native test `grade_local_recovery` compares whole-paragraph
translation, ordinary recovery and the sentence trial on the same input.
It runs Hy first, unloads it, then loads a local Qwen3 8B Q4_K_M grader.
Set `PAPERCUT_HY_TEST_MODEL`, `PAPERCUT_HY_TEST_LANGUAGE` (`es` or `fr`)
and `PAPERCUT_TEST_QWEN3_REVIEW_MODEL`, and supply UTF-8 reader HTML on stdin.
Only verdicts, counts and timings are printed. The grader rates meaning and
marked phrases separately. It reverses the answer labels and abstains on
disagreement. If it misses a control, it withholds that dimension's grade.
An isolated translation that matches an English phrase in the same style
provides a lexical cross-check. Synonyms and context-dependent wording can
disagree even when both translations are valid.

To test whether a group refused by the word-count preflight actually fits
Hy, run the ignored native test `grade_intact_group` with one reader
paragraph on stdin and the same Hy, Qwen and language variables. Set
`PAPERCUT_TEST_TOKEN_COUNTS=1` and run with `--nocapture`. The first prompt
and generated counts correspond to the intact group. Later counts come from
isolated phrase checks. The prompt count includes the chat template, HTML
instruction and inline markers. The generated count excludes the end token.
Elapsed time covers one generation with loaded weights, including prompt
evaluation and decoding, and excludes review and model loading.

The single-passage backend reserves 1,024 of its 8,192 context tokens for
output, leaving a 7,168-token prompt limit. A fitting prompt can still produce
a draft with incomplete text or misplaced emphasis. The test grades meaning,
reports exact same-style phrase matches, and checks a restored note's label,
destination and terminal position. The semantic verdicts are local model
assessments. A reviewer that misses a calibration control abstains on that
dimension.

The native test `replay_one_intact_save` exercises the desktop retry policy
for one indivisible group of 141–190 words in an otherwise split paragraph. It tokenizes the marked-up prompt
before any inference and still reserves the full 1,024 output tokens.
Two oversized groups, a prompt over budget, or resubmitting the identical
whole paragraph are ineligible. A later group failure discards every staged
group. Set the same Hy model and language variables and run with
`--ignored --nocapture`. Empty stdin runs built-in controls through isolated
reader storage. Supplying a single reader paragraph runs the verified
replacement in memory and reports counts and refusal codes only.

The four Spanish and French controls paired a short opening with an
indivisible 150–154-word sentence. Both languages tested a quantity with a
qualifier and permission versus obligation. Hy-MT3 7B on Intel Vulkan kept
all eight intended English spans in the correct style. The two French drafts
translated *demander un délai* as asking for “a deadline” where asking for
more time to review the plans would better preserve the intent. These are
four controlled cases with two shared setups, a limited sample of prose.
The desktop exception applies during bounded paragraph recovery. Larger groups
need separate quality evidence.

A packaged Intel Vulkan smoke test started with one accepted paragraph and
two retained Spanish originals. Cancelling an active retry preserved the exact
saved reader bytes and both retry candidates. On the next retry, the same
English variant gained the recovered paragraph with *only* italic and **three**
bold. The previously accepted paragraph and the labeled original whose final
group failed formatting validation both kept their original markup. After the
save, the library recorded two translated passages, one retained and zero
remaining retry candidates.

The fresh corpus included five original editorial examples per language in
`passage_markup/fixtures/editorial-{es,fr}.html`. Their emphasis highlights
distinctions such as permission versus obligation and indefinite versus
definite articles. No model replies were altered.

The literary sample used four accented, UTF-8 reader paragraphs per book.
The GITenberg HTML files declare Latin-1. After decoding that charset,
selection took 30–125-word paragraphs with at least one emphasis mark, at
least two sentence breaks followed by a capital letter, and only emphasis
elements inside the paragraph. Ranking used mark count, then source order.
Zero-based paragraph indices in ranked order were 8, 68, 338, 529 for
Spanish and 2943, 959, 1675, 238 for French.
[Galdós, *Miau*](https://www.gutenberg.org/ebooks/52392) ·
[Stendhal, *Le rouge et le noir*](https://www.gutenberg.org/ebooks/798)

A further 13 public grammar paragraphs were selected for denser markup.
The Spanish set used paragraphs 13, 14, 48, 46, 9 and 20 of the accentuation
article and paragraph 0 of the pronoun article. The French set used paragraphs
19, 26 and 18 of the pronoun article and 64, 122 and 25 of the participle
article. These are zero-based paragraph positions in the tested HTML snapshots.
Original emphasis and link nesting were kept, and relative links were resolved
against the source wiki.
[Spanish accentuation](https://es.wikipedia.org/wiki/Acentuaci%C3%B3n_del_idioma_espa%C3%B1ol) ·
[Spanish personal pronouns](https://es.wikipedia.org/wiki/Pronombre_personal) ·
[French personal pronouns](https://fr.wikipedia.org/wiki/Pronom_personnel_en_fran%C3%A7ais) ·
[French participle agreement](https://fr.wikipedia.org/wiki/Accord_du_participe_pass%C3%A9_en_fran%C3%A7ais)

| Fresh cases | Whole paragraphs accepted | Additional ordinary recoveries | Additional sentence-trial recoveries | Retained |
|---|---:|---:|---:|---:|
| Spanish (16) | 14 | 0 | 0 | 2 |
| French (15) | 13 | 1 | 0 | 1 |

All three remaining passages failed the source word-boundary check on
ordinary recovery. None triggered an extra sentence call. Acceptance here
measures structural validation. Among 25 grouped drafts available to the
grader, Qwen provisionally passed 22 for meaning and gave inconsistent votes
on three. It accepted a deliberately misplaced italic span in both languages,
so its emphasis grades were withheld. Keep the extra retry in the benchmark
until fresh eligible examples demonstrate a benefit with verified emphasis.

The native test `replay_explicit_examples` compares the ordinary whole-paragraph
draft with a test-only route for spelling examples. It accepts UTF-8 reader
HTML on stdin, using `PAPERCUT_HY_TEST_MODEL` and `PAPERCUT_HY_TEST_LANGUAGE`.
For public controls, set `PAPERCUT_PUBLIC_EXAMPLE_OUTPUT=1` to inspect accepted
drafts. By default the replay prints outcomes and counts only.

The trial accepts a direct child marked `translate="no"` containing a single
short example with both edges at Unicode word boundaries. It replaces that
element with a unique marker, translates the surrounding prose and restores
the original element and nested emphasis after validation. Ordinary italics,
a language attribute, and a protected syllable inside a larger word do not
qualify. All changes take place in a disposable DOM. The desktop retry still
preserves protected passages in the original.

On Intel Vulkan with Hy-MT3 7B Q4_K_M, the two original Spanish spelling
paragraphs and the French editorial paragraph remained in the source language.
For a paired comparison, we marked the seven and six direct italic examples
in copies of the Spanish paragraphs. Both copies translated, restoring all 13
example trees exactly and retaining the unmarked parenthesized syllabifications.
The second English draft used “tilde” where “written accent” would be clearer.
A synthetic marked French example preserved the bold letters inside italic
*rouge* while translating ordinary italic *mur* as *wall*. An unprotected
French control also produced italic *wall* through the normal path.
The experiment supports explicitly protected examples. It gives no basis
for automatically treating every intraword emphasis mark as a spelling example.

A numeric footnote can sit directly after the last letter of a word, as in
`table<sup>12</sup>`. For this case Papercut requires a superscript inside
a local note reference (or a local note reference inside a superscript),
identified by `role="doc-noteref"` or `epub:type="noteref"`. The draft must
keep the same marker, label, nesting, and word-final attachment. Papercut
restores the link destination from the source. This checks the note's structure;
the reader still has to judge whether it refers to the right translated phrase.

When a period immediately follows a numeric note, sentence recovery checks
the word before the note, including a quoted word. A local note link and a
superscript must wrap the same digits. The note and period stay with the
preceding group. An ordinary number, an exponent, or a note attached to a
known abbreviation supplies no new cut.

The synthetic Spanish community garden fixture exercises nested and
cross-sentence emphasis, footnotes, and a long paragraph with repeated marks.
Its deterministic drafts check both successful restoration and preservation
of the entire original when a later group loses a mark. A separate regression
uses four short sentences with hyphenated endings. A period after a lexical
compound such as Spanish *azul-verde* or French *rouge-cerise* can end a
group when Unicode identifies a sentence break and the separator lies outside
the markup. The prefix must have at least two letters, and the suffix must
pass the existing whole-word and abbreviation checks. Abbreviated endings can
still leave the entire paragraph without an eligible cut. In that case the retry
keeps the entire source paragraph without invoking Hy.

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

### Intel NPU trial on Linux

An isolated llama.cpp b12973 OpenVINO 2026.5 build translated with the same
Hy-MT3 7B Q4_K_M GGUF on a Core Ultra 5 325. The host kernel driver was
`intel_vpu`. OpenVINO enumerated `Intel(R) AI Boost (NPU 5010)` after adding
Intel's 1.39.1 user-space driver and compiler to the test process's library
path. Papercut's Linux release still offers Vulkan and CPU.
[llama.cpp release](https://github.com/ggml-org/llama.cpp/releases/tag/b12973) ·
[Intel NPU driver release](https://github.com/intel/linux-npu-driver/releases/tag/v1.39.1)

The NPU and Vulkan servers used build b12973, one slot, six CPU threads,
1,024 context tokens, flash attention on, 99 requested offload layers and
no startup warm-up. OpenVINO used `GGML_OPENVINO_DEVICE=NPU`,
`GGML_OPENVINO_STATEFUL_EXECUTION=0` and a local plugin cache. Alternating
Spanish and French requests used Papercut's markup prompt, seed 42 and no
prompt reuse. Both prompts were 148 tokens. All three runs per language on
each device produced identical English, including **two hours** and *apples*.

To reproduce the short workload, use `llama-server --list-devices` from each
build to get its device ID. Start each server separately with
`--device ID -ngl 99 -fa on -t 6 -np 1 -c 1024 --no-warmup --cache-ram 0`.
Time readiness with `/health`. Send the following paragraphs as separate
chat completions with Hy's HTML instruction, temperature 0.7, top-k 20,
top-p 0.6, repeat penalty 1.05 and a 150-token output limit. Record the
server's token counts, timings and the NPU counter before and after each
request. Model load and reader import are separate costs.

```html
<p>La guía recomienda <strong data-pc="0">dos horas</strong> para recorrer la exposición. El museo abre a las nueve y cierra los lunes.</p>
<p>Les <em data-pc="0">pommes</em> sont rouges et les oranges sont sucrées. Le marché ouvre à neuf heures et ferme le lundi.</p>
```

| Measurement | Intel Vulkan | Intel NPU |
|---|---:|---:|
| First launch to healthy server | 3.02 s | 92.49 s |
| Second NPU launch with plugin cache | — | 58.09 s |
| Warm Spanish request, median | 3.04 s | 2.85 s |
| Warm French request, median | 2.87 s | 3.04 s |
| All four warm requests, median | 2.96 s | 2.95 s |
| Warm prompt processing, median tokens/s | 283.0 | 284.2 |
| Warm generation, median tokens/s | 14.6 | 14.7 |

Warm figures exclude the first request in each language. During the six
requests, the kernel's `/sys/class/accel/accel0/device/npu_busy_time_us`
advanced by 16.00 seconds on NPU and zero on Vulkan. The device counter is
system-wide. Runs were sequential and the translation trial was the only
known NPU workload. These short requests establish that Hy runs on the NPU;
they do not measure whole-chapter throughput, energy use, or a packaged
desktop job. [OpenVINO build and device documentation](https://github.com/ggml-org/llama.cpp/blob/b12973/docs/backend/OPENVINO.md)

#### Concurrent GPU and NPU passage workers

A follow-up used two local servers with those same settings and the same GGUF,
one per device. The workload was eight alternating requests from the two
examples above, with prompt reuse disabled. After warming each language,
GPU-only batches took 24.63 and 24.38 seconds. An earlier batch overlapping a
Rust build took 30.76 seconds and was excluded from the comparison.

On the 23 GiB machine under its existing desktop workload, neither startup
order reached a concurrent request. With Vulkan resident, system
`MemAvailable` fell to 617 MiB during NPU startup. In reverse order, the
cached NPU server became ready in 59.14 seconds and translated both warm-ups,
then available memory fell to 294 MiB during Vulkan startup. In both trials
the harness stopped its own servers after two consecutive half-second samples
below 1 GiB. These are system headroom readings, not model allocation sizes.
Mixed throughput and output agreement remain unmeasured. Keep the single
Vulkan worker configuration on this machine; a larger-memory host would be a
better place to measure simultaneous inference.

The kernel comparison repeated the earlier 128-token prefill and 32-token
generation workload with three timed repetitions, six CPU threads and full
offload. Both b12973 backends used flash attention, which the NPU requires.
Mean rates are in tokens per second.

| Kernel | Earlier CPU, 6 threads | Earlier Vulkan | Matched Vulkan b12973 | Matched NPU b12973 |
|---|---:|---:|---:|---:|
| Prefill 128 | 37.82 | 165.92 | 273.67 | 258.72 |
| Generate 32 | 9.69 | 11.73 | 16.57 | 16.02 |

The NPU was 5.5% slower on prefill and 3.3% slower on generation against
the matched Vulkan build. Use that pair to compare devices. The earlier
columns provide historical context across different builds and settings.
The results support keeping Vulkan as the desktop default.

### Packaged Vulkan measurements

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

The desktop build uses up to six CPU inference threads and defaults to one
passage at a time. On this Core Ultra 5 325, a CPU-only sweep with one, four,
six and eight threads generated 3.23, 8.82, 9.69 and 9.04 tokens/s. A separate
llama.cpp benchmark shared a resident 7B model across two concurrent Vulkan
requests. On a short Spanish/French pair, aggregate generation rose from 11.63
to 14.27 tokens/s, while median individual latency rose from 3.39 to 5.53 s.
The benchmark used greedy decoding with shorter contexts. The whole-chapter follow-up is below.

### Whole chapters on one resident Hy-MT3 7B

The initial trial supported testing two slots in the desktop reader with a
memory check and ordered delivery. This experiment
ran llama-server directly on the Core Ultra 5 325, so it exercises inference
and cancellation without invoking the reader, preview, or document save.

The inputs were all six body paragraphs of Jiménez’s *Tormenta* and all four
of Voltaire’s *Candide* VI, plus a heading for each, using the earlier normalized
EPUB transcriptions. Each trial used one resident Q4_K_M, Vulkan build 12858
(33/33 layers offloaded), six CPU threads, 8,192 context tokens per slot,
the desktop HTML prompt, seed 42, its penalties/top-k/top-p/temperature sampler
and the 1,024-token output cap. Each configuration received a warm-up. The slot
order was 1, 2, 2, 1, with chapter order reversed for the repeats. Times exclude
loading, import and saving. [Spanish edition](https://www.gutenberg.org/ebooks/39209)
· [French EPUB](https://www.ebooksgratuits.com/epub/voltaire_candide.epub)

| Chapter | One slot, seconds | Two slots, seconds | Reduction in mean elapsed time |
|---|---:|---:|---:|
| *Tormenta* | 28.11 / 25.01 | 18.47 / 21.03 | 25.6% |
| *Candide* VI | 41.88 / 40.18 | 28.17 / 29.00 | 30.3% |

Peak sampled Xe resident GTT was 6.53 GiB with one slot and 7.54 GiB with two.
The KV cache grew from 1,024 to 2,048 MiB. Process RSS peaked at 174 and 172 MiB
respectively. On this integrated GPU the driver allocations use shared system
RAM. RSS alone misses them, and adding these measures can double-count pages.
The lowest observed system-wide available memory was 1.23 and 0.71 GiB on the
23 GiB machine, including competing desktop usage. Samples were taken at 100 ms.

All 48 chapter outputs stopped normally and preserved the expected paragraph
and inline tag structure. Eleven of twelve distinct source passages produced
identical English across all four jobs. The remaining French paragraph varied
on one two-slot run. It translated *très pathétique* as “very pathetic” in
place of “very poignant”; its wording of *faux-bourdon* improved. Both
versions retained an erroneous “convinced that he had married his gossip”.
AI review found a material meaning error in the same five source passages
under both schedules (three Spanish, two French including its heading).
All three Spanish *Angelus* spans and the French *san-benito,* span kept their
intended emphasis. Separate Spanish and French controls put **red door** in
bold and *white house* in italics under both schedules, including simultaneous
generation. The literary sample is small and was graded without human review.

After the first streamed output from each active request, disconnecting every
request and polling until all slots were idle took 124–126 ms with one slot
and 148–149 ms with two. A fresh translation succeeded after every cancellation.
Some later paragraphs finished before earlier ones in both batched chapters.
Those observations motivated the packaged reader trial below.

### Packaged two-slot trial

Build with `npm run desktop`. Enable two passages in Translation Setup to try
this Linux integrated-Vulkan mode. The native renderer pairs adjacent eligible
passages. They share a llama.cpp context, each with its own sequence, sampler
and an 8,192-token context limit. After a pair finishes, the renderer validates both
outputs, publishes previews in source order, and moves on to the next blocks.
The document still has a single final save.

Admission uses Linux `MemAvailable` after tokenization and before allocating
each pair. Both sequences reserve space for the longer prompt plus its full
1,024-token output allowance, rounded up to 256-token units. Each sequence
retains the usual 8,192-token upper limit. The estimated KV allocation uses
128 KiB per context token. The guard also leaves 256 MiB for compute and driver
buffers and 1 GiB for the desktop. Short pairs can qualify at 1,600 MiB of
available memory. A pair requiring the full context needs 3,328 MiB. Unknown or lower headroom uses one slot.
If creating the pair context
returns an allocation error, the worker retries those inputs sequentially.
This threshold is a trial setting for this model on shared-memory graphics.
For a repeatable low-memory test, `PAPERCUT_HY_TRIAL_AVAILABLE_MIB=256` caps
the available-memory reading. It can only reduce the measured value.

On a packaged five-passage Spanish HTML fixture, Cancel reached its terminal
UI in 0.96 s after both sequences had sampled a token, with three passages
still queued. Neither sequence finished, no passage preview appeared, and the
source hash, document storage and translation library were unchanged.
On retry, the second passage finished after 22 tokens and the first after 65.
The next eligible pair also finished in reverse. All five preview events
arrived in source order. React displayed the latest available passage per
paint, so intermediate previews could be skipped. The retained Spanish text
kept its language label and italic span. The library and filesystem were
checked mid-job; at completion there was one translation-row insertion and
one promotion of the staged document. The 256 MiB test ceiling selected one
slot and produced byte-identical saved HTML with the same single commit.

The packaged DEB was replayed on a Core Ultra 5 325 with Intel integrated
Vulkan graphics. Each cell is one full job from a fresh profile, with one
model load per job and the same WebKit configuration. The two-slot run
admitted all three Spanish pairs and both French pairs.

| Chapter | End to end, one → two slots | Translating, one → two slots | Peak sampled GPU GTT, one → two slots |
| --- | --- | --- | --- |
| Spanish, *Tormenta* HTML, 7 blocks | 43.59 → 39.95 s (8% less) | 31.75 → 26.99 s | 6.53 → 6.49 GiB |
| French, *Candide* VI EPUB, 5 blocks | 65.90 → 48.70 s (26% less) | 54.23 → 37.45 s | 6.68 → 6.50 GiB |

GTT measures driver-accounted graphics memory for the app. Total process and
system RAM peaks were not measured in this packaged comparison. Each job
saved one English document and retained zero source passages. Comparing the
complete saved texts found wording differences in two blocks per language.
For instance, “amid rends of clouds” became “amid tears in the clouds”.
Both schedules kept all three Spanish *Angelus* spans and the French
*san-benito,* span. Both also rendered the French legal “convaincu d’avoir”
as “convinced that he had”, losing the accusation. This was an AI comparison.

### Longer EPUB and time to first preview

On the same Intel GPU, the complete “Monsieur Myriel” chapter of Hugo’s
*Les Misérables* supplied 17 passages (967 words including its title).
Four packaged jobs ran in alternating order: two passages, one, two, one.
An earlier run overlapped verification and was excluded. Each used a fresh
profile and the same model and EPUB. For timing we pinned the preceding
packaged build, which exposes the same scheduling code through its trial
flag. The desktop controls are verified separately.

In the rebuilt DEB, turning on two passages in Setup showed the Intel GPU
and the two-passage limit before starting. The job decoded both sequences in
one context. After switching acceleration off and relaunching the same profile,
the pre-job summary showed CPU and one passage. That job completed on the CPU.

| Measurement | One passage, both runs | Up to two passages, both runs |
| --- | --- | --- |
| Click to completion | 118.52 / 118.40 s | 99.94 / 96.45 s |
| Click to first preview received in the UI | 4.37 / 4.40 s | 10.88 / 8.47 s |
| Peak app and child processes, proportional set size | 5.27 / 5.27 GiB | 5.34 / 5.26 GiB |
| Lowest system available memory | 11.19 / 11.08 GiB | 11.07 / 11.48 GiB |
| Peak driver-reported graphics memory | 6.69 / 6.69 GiB | 6.47 / 6.47 GiB |

The preview measurement ends at the first frontend event carrying the passage.
Memory was sampled roughly every quarter-second. Process and graphics memory
can overlap on this integrated GPU. Host-wide swap-out was about 126 MiB in
the first paired run and negligible in the other three runs. Each paired
job admitted all eight pairs. Every run delivered 17 ordered passages, kept
both italic spans and saved one English copy. Duplicate runs of each mode
produced identical HTML. Three passages changed wording between modes.
Both rendered Napoleon’s address *Sire* as “My Lord”. The literary review
was performed by an AI.

**Keep one passage as the default and offer two in Advanced.** Pairing cut
mean completion time by 17.1% and delayed the first preview by 5.29 seconds.
A short first passage can wait for its longer partner. Readers translating
in the background can choose the faster completion time. These measurements
cover one machine with ample headroom.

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

### Published-reference desktop baseline

The [frozen rubric and edition credits](../src-tauri/tests/fixtures/translation/published-reference/RUBRIC.md)
cover 12 prose passages across six files. Each language has two contemporary
news paragraphs, two UDHR articles and two literary excerpts in an EPUB.
Facts and style targets were fixed before each input went through the single-slot
desktop renderer on Intel Vulkan with Hy-MT3 7B Q4_K_M. English references stayed
outside the prompt. All six native file-import and render runs completed.
The [paragraph grades and rendered markup](../src-tauri/tests/fixtures/translation/published-reference/desktop-grades.json)
exclude generated headings. Scope scores placement independently of vocabulary.

| Language and format | English delivered | Meaning passed | Correct formatting in delivered passages |
| --- | ---: | ---: | ---: |
| Spanish HTML (news and legal) | 3/4 | 3/4 | 3/3 |
| French HTML (news and legal) | 4/4 | 3/4 | 4/4 |
| Spanish EPUB | 2/2 | 0/2 | 2/2 |
| French EPUB | 2/2 | 2/2 | 2/2 |

Both Cervantes drafts lost concrete objects. A lance kept on a rack became a
lance wielded in its scabbard. In the next passage the horse became a donkey,
although the ages survived. The French news intro retained the partnership,
acronym and link but altered HiiL's published English name (“Hague Institute
for Law Innovation”); the named-entity criterion counts that as a failure.
The second Spanish news paragraph was retained with its emphasis and an
invalid-draft reason. The receipt establishes the refusal, not its cause.
All six French news hrefs and their styled or linked phrases survived. The
French legal draft's “a independent” is a fluency error; the legal meaning
survived. The book/legal styles are experimental controls and the news styles
are editorial. The rubric accepts equivalent wording and treats the original
source as authoritative where a literary translator abridges it.

Eight of twelve passages delivered faithful English with the required formatting.
These are AI grades against published references, and the news pairs translate
back into their English originals. The classics and declaration could be familiar
to the model. Keep the feature positioned as a reviewable draft. A paired,
offline MADLAD-400 3B prose run on these exact inputs would test whether the
lexical failures justify investigating a second engine.

### Plain prose comparison against MADLAD-400 3B

On the same twelve frozen blocks, strip inline elements and preserve their
visible text in document order. Each process loads one model and translates
one paragraph at a time. The ignored native test `benchmark_plain_reference_panel`
reads JSON pairs of language code and text on stdin, using Hy's desktop prompt
and a plain paragraph wrapper. The
[MADLAD runner](../scripts/experiments/madlad_reference_panel.py) takes the same
stdin and a checkpoint directory. It prefixes the text with the English target
token, appends EOS, and uses greedy decoding. We used CTranslate2 4.9.1 and
SentencePiece 0.2.3 with the [pinned Nextcloud INT8 conversion](https://huggingface.co/Nextcloud-AI/madlad400-3b-mt-ct2-int8/tree/aa32bbdeba7880eff2096ec044cb155a340a9400).
The 2,950,208,329-byte model binary matched its published SHA-256.

| Core Ultra 5 325, one run per setup | Hy-MT3 7B Q4_K_M, Intel Vulkan | MADLAD 3B INT8, CPU, four threads |
| --- | ---: | ---: |
| Nonempty visible drafts | 11/12 | 12/12 |
| Faithful visible drafts | 8/12 | 7/12 |
| Process elapsed including load | 66.45 s | 21.61 s |
| Peak sampled process-tree PSS | 4.91 GiB | 6.79 GiB |

An AI reviewer scored randomized, model-anonymous pairs against the frozen
facts. Six passed for both, two only for Hy (both Verne), one only for
MADLAD (Spanish news), and three for neither (both Cervantes and the HiiL
name). MADLAD introduced “left” for Fogg's honorific and “favorites” for
sideburns. Both failed on the horse in Cervantes. After unblinding, inspecting
Hy's apparently empty news draft revealed faithful English embedded in a
malformed opening paragraph tag. Counting raw semantics alone would give Hy
9/12, but no English was visible to the parser. Preserve that distinction in
future scoring. [Grades and exceptional raw draft](../src-tauri/tests/fixtures/translation/published-reference/plain-model-grades.json).

Keep Hy as the desktop model. MADLAD's faster CPU result merits keeping it
as a comparator, but gives insufficient reason to build a formatting path.
The timings compare complete local configurations, including import/startup
and model loading in each process. PSS was sampled roughly every 250 ms and
excludes unattributed GPU memory. This small panel cannot rank the models
generally or measure chapter throughput. A focused next experiment is to
measure how often rejected drafts actually contain recoverable English and
test any proposed wrapper repair against corrupt inner markup before shipping it.

### Can a malformed paragraph wrapper explain the refusals?

The archived plain Spanish news draft has two independent XML errors. It starts
with `<p For years,` and uses the HTML entity `&nbsp;`. Inserting the missing
`>` alone still fails Papercut's save check. In a test, correcting the opener
and representing the same nonbreaking space as `&#160;` recovers exactly the
visible English previously graded faithful. The plain arm stripped emphasis
from the input, so this result establishes nothing about the placement of italics.

Across 352 raw Hy 7B calls (319 distinct outputs) from the old, fresh,
published, negation and Vulkan replay JSONL archives, zero trimmed drafts
started with `<p` followed by whitespace. Another 30 calls in the slot timing
trials and 16 in the footnote-context trial had no such opening. These are
selected benchmark outputs with repetitions. Jobs that saved only a refusal
reason cannot tell us how often this defect occurs in reader documents.

The candidate lives in native tests. It requires a closing paragraph tag and
submits the corrected draft to the existing save validator. Controls restore
the original emphasis on “town” and refuse a mismatched closing tag, dropped
emphasis, an unclosed draft and an attribute-like opener. A closed wrapper and
valid markup alone cannot establish that every source sentence was translated.

`audit_tagged_reference_wrappers` repeats inference on the two imported
paragraphs from each of the six public fixtures using one loaded Hy 7B and
Intel Vulkan. The replay took 78.56 seconds. The current validator accepted
11/12 and the experimental repair recovered the one refusal. The other eleven
were checked for structural acceptance only in this replay. The rejected
Spanish news draft has the same malformed opener,
but its space is ordinary and its emphasis marker is intact. Inserting the
delimiter restores “For years”, the quoted “surplus women”, and the reference
to women whose profiles appeared there. Only *shengnü* is italic. The recovered
passage passes the frozen meaning and formatting rubric on AI review. The two
observations (plain and tagged) concern the same source sentence.

The smallest next desktop experiment is an opener-only repair after strict
validation fails on a completed draft. Exercise the actual save and retry
paths, including extra attributes, injected elements, missing protected labels,
generation cutoffs and cancellation. Replay fresh Spanish and French documents
and count additional recoveries and incorrect acceptances separately. Keep
entity handling separate unless a tagged case requires it. For improving
meaning beyond this one recovery, use the published facts to evaluate a
targeted terminology or edition-glossary trial, including passages where the
glossary should have no effect.

### Packaged paragraph opener recovery

On desktop, a completed draft such as `<p For years, …</p>` first goes
through the strict XML parser. Only a missing-equals parse error on a
prose-shaped opener can trigger replacement of the single space after `p`
with `>`. The resulting draft must pass the full save checks, including
emphasis markers and protected reference labels. No extra model call is
needed during the initial job. HTML-only entities such as `&nbsp;` remain
outside this repair. Generation limits and cancellation bypass it.

The packaged upgrade trial uses the public Spanish news fixture plus a fresh
sentence about library hours. The previous Debian build translated two of
three paragraphs and saved the news passage in Spanish. Its metadata recorded
zero retry candidates after automatic recovery. To exercise the older
retry-eligible format, the trial set the disposable copy’s candidate count
to one. It kept the actual reader, source fingerprint and translated passages
from the previous build. A zero-candidate document requires a new translation
job to use the fix. This stage adds no library migration.

The updated Debian package built with `npm run desktop -- --bundles deb`.
WebDriver ran initial jobs and a saved retry on the Intel Vulkan device.
The Spanish job delivered 3/3 English passages with only *shengnü* italic
and **Thursday** bold. Cancelling the eligible retry left the English reader
byte-identical. Completing it updated that same reader, preserving the text
and markup of both previously accepted paragraphs. The reader regenerated
section indices to include the recovered paragraph.

The fresh French HTML delivered 2/2 English passages and preserved the marked
spans. The museum schedule was faithful. The second paragraph rendered **deux
cartes** as **two cards**. “Maps” was intended, but the isolated French sentence
also allows “cards”. Treat that result as ambiguous and give a future lexical
test enough context to distinguish the senses. The packaged trial establishes
one recoverable real refusal. It does not measure how often refusals are
recoverable in long books.

### Terminology and context on lexical failures

One loaded Hy-MT3 7B Q4_K_M on Intel Vulkan translated eight tagged passages
three ways. Each case used the desktop prompt alone, a hand-supplied glossary
hint, and a single source-language context sentence. The candidates added
their hint and an HTML boundary to the standard prompt. Arm order rotated
by passage. The three published targets were selected for known failures.
Five fresh controls included correct, unrelated and wrong-sense hints.
An AI reviewer graded shuffled drafts with the arm labels hidden against
the [passage rubric](../src-tauri/tests/fixtures/translation/published-reference/RUBRIC.md#terminology-and-context-trial).
Scope measures which phrase carries the style or link, independently of
whether the chosen English word is accurate.

| Eight passages per arm | Faithful English | Correct emphasis and link placement | Generation on loaded model |
| --- | ---: | ---: | ---: |
| Desktop prompt | 4/8 | 8/8 | 43.4 s |
| Terminology | 4/8 | 8/8 | 41.9 s |
| Context sentence | 4/8 | 8/8 | 42.5 s |

All 24 drafts passed restoration. Terminology fixed HiiL's published name
and recovered both horse and saddle in the fresh Spanish control. It also
turned a shipyard repairing boats into a rack and a playing card into a map,
despite the instruction to use a hint only when its sense fit. On Cervantes,
the hinted household passage recovered the horse but turned the housekeeper
into a mistress. The opening passage used both glossary entries but produced
“those who lance on a rack”. Matching a glossary string would incorrectly
credit these drafts.

The context arm passed the same four passages as baseline. It did improve
one failed control from “donkey” and “chair” to “pony” and “saddle”. We graded
“pony” as an unsupported narrowing of the source; accepting it would give
context 5/8. One run per arm on this selected panel does not establish a
throughput difference or a general translation accuracy rate.
[Rendered passages and grades](../src-tauri/tests/fixtures/translation/published-reference/terminology-grades.json).

Keep the desktop prompt. The most promising narrower experiment is verified
proper names when a source link identifies the organization. Compare against
baseline on fresh linked names, similarly named organizations and unrelated
or missing links. Grade the surrounding sentence as well as the name and link.
The present trial supplied the correct name manually and did not test lookup.
To reproduce it, run the ignored native test `benchmark_terminology_and_context`
with the local GGUF path in `PAPERCUT_HY_TEST_MODEL`.

### Verified organization names on linked passages

Ten fresh authored sentences (five Spanish, five French) went through one
loaded Hy-MT3 7B Q4_K_M on Intel Vulkan. The baseline used the desktop prompt.
The candidate added the official English name only when both the source
anchor label and exact URL matched a local four-organization catalog. Six
anchors qualified across four passages. The two missing-link, two mismatched-
destination and two generic nearby-link passages used the baseline prompt in
both arms. Both arms ran for every case, alternating which went first.
[Sources and grading criteria](../src-tauri/tests/fixtures/translation/published-reference/RUBRIC.md#verified-linked-organization-names).

Every pair produced identical raw drafts, including all four hinted passages.
An AI reviewer graded shuffled outputs with the arm hidden. Both arms preserved
the sentence meaning in 10/10 drafts and delivered faithful English in 9/10
passages. “Publisher” was accepted as a possible reading of the isolated
Spanish *editora*. Seven of eight linked passages delivered English with the
correct anchor wording, destination and emphasis; both unlinked passages
stayed unlinked. All source destinations survived, including the deliberately
mismatched ones. Generation took 36.56 seconds for baseline and 35.87 for the
candidate, excluding load. One run per arm cannot establish a speed advantage.
[Source, draft, rendered output and grades for every pair](../src-tauri/tests/fixtures/translation/published-reference/organization-grades.json).

The French migration draft correctly restored the organization's English name
and kept the date unchanged. The source placed the elided article outside the
bold linked name (`l’<a …><strong>Organisation …</strong></a>`). The save
validator classified the transition as `format-source-word-boundary` and kept
the source. Its existing French elision exception requires italic text.

Keep the desktop prompt. The trial established abstention on these six
controls but no improvement on the matched names. Exact catalog matching
here covers neither arbitrary URLs nor unseen aliases. The next experiment
should replay French elision before plain linked, bold linked and italic
proper names alongside mid-word link and misplaced-emphasis controls.

### French article before a linked name

Papercut accepts a source boundary such as
`l’<a href="…"><strong>Organisation …</strong></a>`. Unicode groups the
article and the first word together, while the author links only the name.
The source check now recognizes a plain or bold ordinary link here, alongside
the existing italic case. It requires an unstyled article, a straight or curly
apostrophe and an uppercase initial after it. The English link must still
start and end at valid boundaries. The source supplies the destination and
formatting. The translation prompt and model are unchanged.

Regression cases cover plain, bold and italic links, uppercase and lowercase
articles, and both apostrophe forms. They also exercise a link beginning
inside an ordinary word, a lowercase suffix after the article, a link ending
inside a name, and an English draft splitting a word. Each rejection keeps
the source paragraph intact.

Replaying the ten frozen organization drafts through restoration delivered
10/10 English passages, up from 9/10. The other nine matched their archived
reader HTML exactly. A separate Debian package built with
`npm run desktop -- --bundles deb` translated the five French cases on Intel
Vulkan in an isolated library. The single saved English document contained
all five paragraphs and their source destinations. Only **International
Organization for Migration** was bold and linked in the recovered sentence,
which also preserved the translator's action and the unchanged date.

For a job whose selected source language is French, ordinary links may also
follow an unstyled elided article or preposition (*l’* or *d’*, including
straight apostrophes) before a lowercase word. The complete alphabetic
word after the apostrophe must start inside the link and remain in the same
formatting run. The English word boundaries, protected reference labels and
source-owned destinations are still checked. This applies during initial
translation, sentence recovery and saved retries.

### Published-document acceptance after the French elision fix

Tested the Debian package built for the elision change at `8b38d253` (package
SHA-256 `9370c6d87c365cc15c5b4b00596a90d995b2cb9c397abc3d4a5f3303905093af`).
WebDriver opened each file in its own empty Papercut library, selected the
source language and submitted a single desktop job using the installed Hy-MT3
7B Q4_K_M on Intel Vulkan. Timings run from clicking Run Translation to the
completion notice, including model loading. Inspect the saved English HTML
alongside the imported source reader. Count a passage as faithful when it
preserves the facts, relationships, qualifications and literary images;
awkward English alone does not fail a passage. Grade the meaning of the
emphasized and linked phrases separately from the presence of their tags and
destinations. Report retained source separately from incorrect English.

The four inputs were new to this branch's acceptance runs. The HTML files
contain the news headline, dateline and all body paragraphs, with inline
formatting and links preserved. Wiki navigation, media and source lists were
excluded. For EPUB, wrap each complete short literary piece in a one-chapter
edition using the published-reference fixture's OPF and spine. These compact
editions exercise desktop EPUB import; they do not measure whole-book latency.

| Input | Published revision |
| --- | --- |
| Spanish HTML | [Wikinoticias, solar eclipse from Brazil to Mongolia](https://es.wikinews.org/w/index.php?oldid=608821) |
| French HTML | [Wikinews, lunar and solar eclipses](https://fr.wikinews.org/w/index.php?oldid=299014) |
| Spanish EPUB | [Juan Ramón Jiménez, *Platero y yo*, VII, “El loco”](https://es.wikisource.org/w/index.php?oldid=1630494) |
| French EPUB | [Jules Renard, *Histoires naturelles*, “Le Cygne”](https://fr.wikisource.org/w/index.php?oldid=10404122) |

| Document | App passages | English saved | Original retained | Faithful body paragraphs / all body paragraphs | Job time |
| --- | ---: | ---: | ---: | ---: | ---: |
| Spanish news | 7 | 7 | 0 | 5/5 | 54.6 s |
| French news | 5 | 4 | 1 | 1/4 | 114.8 s |
| Spanish chapter | 7 | 7 | 0 | 2/5 | 27.1 s |
| French chapter | 12 | 12 | 0 | 8/10 | 30.5 s |

Each job produced one English document. The saved blocks matched the UI
coverage counts. The 31 app passages include six headings (the EPUB reader
adds a book heading to each chapter heading) and one standalone Spanish
dateline. Those seven passed. Among the 24 body paragraphs, 16 were faithful,
seven had meaning errors and one stayed in French. These are AI judgments
against the source, with no independent bilingual review. Treat the counts as
a diagnostic for these documents, not a general estimate of model accuracy.

| Body paragraph (one-based) | Meaning issue in the saved reader |
| --- | --- |
| French news 2 | Retained with `reference-label`. The source has a raised ordinal letter in the century number. The saved file records the reason but does not identify which draft change triggered it. |
| French news 3 | A cardboard support became a “protective cardboard box”, adding a physical object to a quoted instruction. |
| French news 4 | Improvised protection became “wealth-protection”, losing the point of the warning. |
| Spanish chapter 1 | Sustained cries became loud cries. The strict grade counts the lost duration; the rest of the scene is recognizable. |
| Spanish chapter 4 | The distant threshing floors became “high eras”. |
| Spanish chapter 5 | The children repeat “madman” in broken syllables. English gives “The car! The car!”, severing the echo of paragraph 2. |
| French chapter 2 | The swan withdrawing its neck became “he removes”, leaving the action incomplete. |
| French chapter 5 | The swan being disillusioned only briefly became an impersonal statement about a remaining moment. |

Of the 55 source anchors, 39 appeared on the corresponding English phrases;
the other 16 remained on the original French phrases in the retained block.
Zero missing or misplaced anchors and zero misplaced bold/italic spans were
observed. All nine such spans appeared in English (one bold date and eight
italic quotations). Both published chapters were plain prose. Two dateline
line breaks disappeared during translation: one trailing break in the Spanish
date and one meaningful separator between the French date and its lead.
The French lead also contained awkward English word order, though its factual
content survived.

Keep the feature positioned as a reviewable draft. The first targeted recovery
trial should isolate the French ordinal from ordinary footnotes, mathematical
superscripts and linked note labels. Replay the single refused paragraph and
check its dates, quantities, link scopes and ordinal before changing the
validator. Track the dateline separator separately. The seven delivered meaning
errors need their own evaluation; structural recovery cannot establish their
accuracy.

### Isolated French century ordinal trial

The public French eclipse paragraph reproduced its `reference-label` refusal
on Intel Vulkan with Hy-MT3 7B Q4_K_M. Its only fixed label was the raised
`e` in `XXI<small><sup>e</sup></small> siècle`. Hy kept the marker IDs and
returned `st` inside the superscript, leaving the awkward English form
“XXIst century”. Papercut correctly refused a changed fixed label. The original
generation took 30.4 seconds.

For the paired trial, represent that one expression on a disposable source
copy as `<abbr>XXI<sup>e</sup></abbr> siècle`. Papercut already sends this
explicit abbreviation as ordinary `XXIe siècle` text. Hy returned “21st
century”, and the existing validator restored the whole English paragraph.
Generation took 27.8 seconds. This single pair measures a recovery outcome;
it cannot establish a speed difference. To reproduce the baseline on commit
`ca80147e`, pass the imported source
HTML of the second French news body paragraph to the ignored native test
`benchmark_century_ordinal` on stdin with `PAPERCUT_HY_TEST_MODEL` set.

AI review against the source passed meaning and link placement. January 4,
2011, the start and approximate end times, the Swedish maximum at 08:50 UTC,
and the Paris-time qualification survived. So did the fraction of the solar
disk, the four partial solar and two total lunar eclipses, and six occurrences
during the century. All 16 destinations were restored on their corresponding
English phrases, including the three separately linked date components.
The English still has awkward grammar (“first eclipse partial”). The trial
uses a native paragraph restore; the existing packaged document was not
rewritten.

A regression control places an explicit century abbreviation beside a
mathematical superscript `e` and a linked numeric note. Changing either
protected label refuses the draft and preserves the original paragraph.
Keep fixed-label validation. The next step is to qualify a French-century
recognizer during source planning, with fresh centuries, ambiguous superscripts,
link targets and wrong-number English controls, before a packaged replay.

### Automatic recognition of a raised French century suffix

For the reader spelling `XXI<small><sup>e</sup></small> siècle`, Papercut
keeps the suffix styling in the source and sends the word `XXIe` to Hy.
Recognition requires a canonical Roman numeral from I through XXI, the
matching suffix (`er` for I, `e` otherwise), and a single lower-case
`siècle` in the paragraph. It checks adjacent text nodes and attribute-free
wrappers. IDs, linked notes, exponents, noncanonical numerals and ambiguous
contexts retain their normal markup checks.

The structural validator also checks the English ordinal. It accepts the
corresponding numeric or spelled-out ordinal, including an adjective such
as “first-century”, in the same
link and emphasis scope. A changed or absent number, an extra century mention,
or a number moved out of its original link refuses the draft. This check
applies to the newly recognized form. Sentence meaning still requires review.

The first packaged control run accepted three of four fresh French passages.
Hy translated the fourth correctly as “The first-century fragment bears two
names.” The validator initially required a space before “century”. With the
adjective check, the rebuilt Linux desktop app saved all four in English in
16.9 seconds on Intel Vulkan. Source-to-English review passed all four,
including the manuscript's twelve leaves, the newer binding, the thirty-year
gap between towers and the fragment's two names. The catalogue link covered
“14th century” exactly. A regression rejects “twenty-first-century” when the
source says first.

The full packaged eclipse replay saved one English document in 85.8 seconds.
Coverage rose from four of five passages to five of five. In the recovered
paragraph, AI review found the dates, times, fractions, eclipse counts and
“21st century” faithful, with all 16 link destinations on their corresponding
terms. “First eclipse partial” is awkward English. The heading and other three
body paragraphs matched the previous English text, including two previously
identified meaning errors. The dateline still runs into the lead. A follow-up
should test preserving an interior dateline break alongside trailing and
soft-wrap controls.

### Dateline breaks in translated articles

When an HTML paragraph begins with a small-print label followed by a plain
`<br>` and more prose, the saved English copy restores the break immediately
after the translated label. The source markup supplies its position. No
additional model call is needed. Ordinary line wraps within prose and a
trailing break on an otherwise standalone date still collapse. A native
regression covers all three cases and a label with no following break.

In the packaged Intel Vulkan replay, French news saved 5/5 passages in
93.1 seconds. The saved reader has one break between the small date and the
lead. Spanish news saved 7/7 in 56.4 seconds, with no extra break after its
standalone date. Each job produced one English document. Every passage's
text, link destinations, link text and emphasis matched the preceding saved
baseline for that language. This carries forward the earlier AI meaning
grades of 2/4 French and 5/5 Spanish body paragraphs. In particular, the two
French safety-advice errors remain. Coverage is a count of delivered
passages, not a translation accuracy score.

### Targeted plain-English recovery experiment

The ignored native test `benchmark_refused_group_alignment` compares two
outcomes after a paragraph has entered sentence-group recovery. Each group
gets the normal marked translation first. Only a refused group gets another
generation, this time as plain English. SimAlign projects the source marks
onto that draft, and Papercut applies the normal restoration checks. The
trial also assembles a bilingual candidate in memory, marking unresolved
groups in the source language while keeping accepted groups in English.
It measures source words retained, elapsed time and the number of extra
generations. It does not write a reader or alter desktop job behavior.

Supply UTF-8 source HTML on stdin and set `PAPERCUT_TEST_PARAGRAPHS` to
one-based, comma-separated paragraph numbers after import. Use the local Hy,
Qwen and SimAlign paths from the alignment trials, the source language, and
`PAPERCUT_TEST_ALIGNMENT_METHOD=fallback`. Only counts, timings, status codes
and grades are reported. The even-numbered grade for each paragraph (twice
its ordinal) evaluates the complete candidate's meaning when English exists
for every group. Its emphasis grade is inapplicable because its text is plain.
The next grade covers the groups actually restored in English. A separate
bilingual check tests continuity across the language switch and withholds
judgment if the reviewer misses a deliberately reversed claim.

The four fixed-English placement controls still restore exact ranges, including
a repeated number, a multiword quantity, negation outside emphasis and reordered
adjacent styles. These controls measure alignment on known English. Use the
reader's source wording to assess meaning separately. A mixed-language
candidate still needs evaluation as a partial draft even if every retained
source word can be accounted for.

Keep this fallback experimental. The local reviewer distinguished the correct
meaning control from changed quantities and negation, but gave a passing grade
when italics moved from the quantity to the noun. Withhold its emphasis grades.
A successful restoration proves that all required markers could be rebuilt;
it does not establish that each one highlights the right English expression.

### Exporting a review copy

On desktop, choose **Export Review ZIP** beside a saved translation of an
imported HTML article or EPUB. Extract the ZIP and open the English HTML.
The top note identifies the translation model and links to the complete
original HTML or EPUB using a relative path. Passages that needed simpler
formatting are grouped with their label and original text for comparison.

New HTML and EPUB imports keep the original file bytes alongside the reader
copy. Export verifies those bytes against the source document ID. For older
imports or documents restored from a Library transfer, reimport the identical
original file if prompted. The normalized reader HTML cannot reconstruct an
original EPUB or reproduce the exact HTML file. External resources referenced
by the original HTML still have their original availability requirements.

### Reading during a job

Choose **View Live Draft** on the progress card to open a reading dialog.
The document has its own scrolling area, so changes to the progress card
do not move the text. The dialog opens only when requested. Close it or
press Escape to return to the job. Reopening the dialog resumes at the same
scroll position. Opening and closing use a short fade and a small vertical
movement. The dialog skips both when the system requests reduced motion.
When you are reading at the end, each new English passage appears from left to right. The
first 32 characters appear individually. Longer passages continue in small groups
in reading order, finishing within three seconds. The full passage is already available
for reading and selection. Earlier text, retained originals and readers with
reduced motion are unaffected.
The progress bar uses the tonal track
from audiobook generation in light and dark themes.
[Nielsen Norman Group on progress indicators](https://www.nngroup.com/articles/progress-indicators/)
and [modal and nonmodal dialogs](https://www.nngroup.com/articles/modal-nonmodal-dialog/).

The live reader fetches complete passages in ranges. The progress event carries
counts so a closed dialog does not repeatedly receive the document. Heading level,
bold and italics come from the text prepared for the saved reader. The saved
document remains the place to follow links and inspect the original.
