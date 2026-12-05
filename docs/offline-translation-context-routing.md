# Selecting the preceding paragraph before generation

This is a single-slot Intel Vulkan experiment on Hy-MT3 7B Q4_K_M. Desktop
still uses plain paragraph generation. A document is a sequence of individual
requests. The proposed input contains the current paragraph and at most the
immediately preceding source paragraph from the same chapter. Earlier requests
use none of the next request's input budget.

## Frozen rule and budget

The [runner](../scripts/experiments/route_translation_context.py) considers
context only for a small set of opening source cues. In French these include
possessives and selected pronouns. In Spanish they include possessives,
pronouns and an accented verb-ending heuristic; that spelling alone cannot
identify a verb or its subject. On the earlier 18 development passages it
selected eight, yielding 13 whole-passage passes versus ten plain. It avoided
the crate regression but missed the ticket repair. Those inputs informed the
rule and do not count as evidence of generalization.

Tokenize the rendered chat template, including instructions and markup, before
generation. The desktop single-slot limit is 8,192 tokens with 1,024 reserved
for the reply. Use contextual input only when it fits 7,168 input tokens. Drop
the predecessor if adding it would overflow. If the target alone exceeds the
limit, report that it needs grouping; the research runner skips generation.
Desktop has its own bounded sentence recovery. Passing admission cannot
predict that a complete English reply will fit the separate output allowance.

Synthetic tokenizer stress used repeated “bibliothèque” (one space per word)
inside the same paragraph prompt. Word counts are illustrative; the tokenizer
determines the decision.

| Target words | Previous words | Plain tokens | With context | Decision when context requested |
| ---: | ---: | ---: | ---: | --- |
| 650 | 650 | 2,708 | 5,334 | Include previous |
| 650 | 6,000 | 2,708 | 26,734 | Translate target alone |
| 6,000 | 650 | 24,108 | 26,734 | Needs grouping |

## Held-out chapters

The rule was frozen before generating Jonah 3 (Spanish Reina-Valera 1960)
and Ruth 2 (French APEE). The earlier trials used different chapters of
those books. Each input line was one complete verse paragraph in source
order. The first had no predecessor. Each remaining target ran with both
prompts for a paired comparison. The selected policy takes the arm chosen
before generation; actual deployment would generate only that arm. Review
the whole English against the source, chapter context and KJV edition with
arm labels hidden. The passages are plain prose, and familiarity with these
texts is possible. This benchmark measures generation; it does not import or
save an EPUB. [Source editions](https://github.com/thiagobodruk/bible/tree/4c8b8a4a7bd75fee381e1b55523b152191d6a1a5/json)

| Whole-passage meaning | Plain | Selective | Always attach predecessor |
| --- | ---: | ---: | ---: |
| Spanish, 10 verses | 7/10 | 8/10 | 8/10 |
| French, 23 verses | 21/23 | 21/23 | 22/23 |
| Combined | 28/33 | 29/33 | 30/33 |
| Context requests | 0 | 8 | 31 |
| Largest input, tokens | 218 | 256 | 300 |
| Sum of chosen generation requests | 119.5 s | 117.7 s | 121.1 s |

All 33 targets generated an English draft in each policy; none exhausted the
input or output budget. The maximum observed output was 71 tokens. Times
exclude preflight HTTP calls, startup and saving, and come from one serial
run. They provide no evidence for a speed advantage.

In Jonah 3:4 the deadline became “within forty days” in the plain draft;
context preserved “in forty days.” The selector took this repair. All policies
misread the opening Spanish verb *vino* as wine and added a circumference
to a three-day journey. In Ruth 2:10 and 2:16 the selector missed repairs
to the bowing person's face and to which part of the sheaf the workers
should pull out. It also avoided the always-context regression in 2:8,
where gleaning became reaping. Other verses passed for material meaning;
awkward English and differences solely from the reference edition were
allowed. One plain-content English response lacked a paragraph envelope.
The meaning score does not assert that any particular draft passed the
native save validator. Of eight selected calls one repaired a baseline failure,
seven produced no whole-passage gain and none damaged a passing baseline.
Always-context repaired three and damaged one. These are AI grades on two
related-to-development texts, with few opportunities for repair. Keep the
selector experimental.

To reproduce, export the named chapter from the corresponding edition as
UTF-8 with one verse per line. Run the script once per chapter and language
with a local Q4 server on Intel Vulkan, one slot and an 8,192-token context.
The runner uses the server's template/tokenizer before choosing an arm.

## Packaged document checks

Use the ordinary desktop job with one Intel Vulkan slot and inspect the saved
reader HTML. Count a passage marked as an original separately from accepted
English. The two four-chapter EPUBs test chapter order and coverage with many
short paragraphs. The two original HTML fixtures test long paragraphs with
inline formatting, a link, and several actors.

For the [Spanish nursery](../src-tauri/tests/fixtures/translation/continuous-prose/es-inventory.html),
check that Lucía owns the annotated catalogue, that both drawings show the
same plot and that the trees stay in the courtyard. Only the signs go to the
entrance. The italic restriction concerns the spring count, the bold entry
records two trees being held, and the link refers to the plot record.

For the [French theatre](../src-tauri/tests/fixtures/translation/continuous-prose/fr-inventory.html),
check that Mireille owns the plan, that the crates have yet to be authorized
for removal and that only the box goes to Paul. The key is for the back door
only (italics), two crates need checking (bold), and the catalogue entry is
linked. Check each saved link destination against its source as well as the
words inside the link.

The packaged Spanish EPUB saved all 48 verse paragraphs and five headings
in order in 205.9 seconds. Its generated book heading still read “Jonás” even
though the chapter headings used “Jonah.” In 4:2 the third-person *oró* became
“You prayed,” and in 4:8 an east wind became a southerly wind. In 3:3 the
draft added “in circumference.” All three passed the save checks. These
examples are from the saved document, which can differ from the chat runner
even on the same verse.

The French EPUB saved all 85 verses and five headings in order in 365.3
seconds. Ruth 1:10 still addressed Naomi as “him.” In 2:8 the saved English
used “reaping” for *glaner*. In 3:10 the blessing, comparison with the
earlier kindness and both classes of young men survived. These are semantic
spot checks. The full-book counts measure delivery and order.

Both HTML fixtures saved four of four passages. Their longest paragraphs were
441 Spanish words and 355 French words. Each file had ten emphasis spans
and one link. The packaged job took 62.3 seconds in Spanish and 55.1 in
French. Both destinations and their visible link scopes survived, as did the
italic ranges crossing a sentence boundary and the bold ranges nested inside
them. In Spanish the bold negation grew from *no* to “was not.” The French
spans covered the intended concepts, although one emphasized phrase itself
was mistranslated.

The Spanish long paragraph opened with “Your catalog” even though Lucía owns
it. The two trees stayed in the courtyard and the signs went to the entrance.
In French the plan remained hers and the crates were held, but *le décor
d'une pièce ancienne* became “the set for an old room.” In this theatre it
refers to a set for an old play. Both long paragraphs therefore failed a
whole-passage meaning grade despite successful delivery.

As a control, unwrap every bold and italic element in copies of the same
inputs, verify that their visible text is identical, and keep the link.
The packaged jobs again delivered 4/4 in both languages (Spanish 55.9 s,
French 48.9 s). “Your catalog” persisted. French produced “the set for an
old play,” while keeping the same link destination. This single paired
result shows why formatting and meaning need independent grades. Removing
emphasis would itself lose a required part of the document.

The frozen opening cues select both long paragraphs (*Su catálogo*, *Son
plan*). Compare the central paragraph only in the chat runner, with HTML
attributes replaced by numbered marker IDs and the preceding paragraph
supplied as visible source text. Both arms returned the complete marker
tree, including the nested emphasis and link ID.

| Long paragraph | Input tokens plain / context | Output tokens plain / context | Effect of context |
| --- | ---: | ---: | --- |
| Spanish | 894 / 999 | 611 / 608 | “Your catalog” became “Her catalog.” Both arms called the office box a drawer and bolded “was not.” |
| French | 758 / 851 | 496 / 496 | “Her plan” became “His plan,” changing the intended owner from Mireille. Both arms still used “old room.” |

One intended owner improved and one regressed. The French predecessor
introduces both Paul and Mireille. More source text fits comfortably here
but does not reliably disambiguate the owner. Keep the desktop prompt as
shipped. A useful next recovery experiment is a matched set of long
paragraphs with progressively more inline marks. Record the first failing
group and validator reason, then vary a single safe split while holding the
wording constant. Grade exact scope and whole-paragraph meaning as well as
the number of source words recovered.

## One extra cut in a refused group

The diagnostic `compare_one_recovery_cut` uses the desktop recovery planner and
Hy-MT3 7B Q4_K_M on one Intel Vulkan slot. Each language has a forty-sentence
bulletin in three versions. Wording is identical. The versions mark neither
phrase, italicize the weekday, or italicize the weekday and bold the item.
The Spanish paragraph has 400 words and the French has 520.

Generate inputs with `python scripts/experiments/early_split_bulletins.py es
--weekday-control` (or `fr`). Pipe one language at a time into the native
test with `--ignored --nocapture`, setting `PAPERCUT_HY_TEST_MODEL` and
`PAPERCUT_HY_TEST_LANGUAGE`. Set `PAPERCUT_PUBLIC_EXAMPLE_OUTPUT=1` for
these generated controls to inspect restored English. The diagnostic reports
baseline group times and the first refusal. It applies one extra safe
sentence boundary to that group, then checks the remaining baseline groups
to identify any later refusal. A paragraph counts as recovered only if every
group passes. Timing covers generation and restoration; model startup, whole
paragraph generation and document saving are outside the measurement.

For meaning, check forty transactions in source order, quantities 1 through
40, weekdays cycling Monday through Friday, and the correct item changing
every eight transactions. The Spanish transactions are deliveries at the
reading room. The French library receives items for the reading room.
Check that each italic span covers just its weekday and each bold span just
its item. Grammar and fluency are assessed separately from these events.

| Language and marks | Baseline groups accepted | First refusal and extra cut | All 40 transactions delivered after trial | Baseline group time + extra time |
| --- | ---: | --- | --- | --- |
| Spanish, none | 4/4 | No refusal | Yes | 53.3 s |
| Spanish, weekday | 4/4 | No refusal | Yes | 77.7 s |
| Spanish, weekday and item | 4/4 | No refusal | Yes | 119.5 s |
| French, none | 5/5 | No refusal | Yes | 53.5 s |
| French, weekday | 4/5 | Group 3 missing marker; both halves passed | Yes | 70.8 + 16.3 s |
| French, weekday and item | 4/5 | Group 3 missing marker; first half still missing a marker | No | 109.3 + 9.2 s |

Both French failures cover transactions 17–24 (104 source words). With
weekday italics alone, the extra cut restored all eight weekdays around
the correct English words. Because the other four groups passed, this made
a 520-word paragraph structurally deliverable. With the additional bold
items, the paragraph still failed. The 32 transactions in passing groups
cannot count as a complete paragraph. The diagnostic times include later
baseline groups even after an earlier refusal.

In the five complete drafts, quantities, weekdays, item sequence and the
reading-room transaction survived. Spanish included awkward “book(s)” inside
the correct bold range. In French, both the plain draft and the repaired
weekday-only draft narrowed *plans* to “floor plans” for all eight entries.
The wording supplies no such restriction. A fully restored French paragraph
therefore still fails a strict meaning grade. All delivered weekday/item spans
covered the intended words, including in the four passing groups of the
densest French paragraph.

One of two refused variants became deliverable, both failures in the same
French wording. Keep the extra cut experimental. Next test fresh narrative
groups with nested and cross-sentence emphasis, a link and an uncuttable
control, then grade the complete paragraph against its source. If that
generalizes, measure cancellation and atomic saving through the desktop path.
