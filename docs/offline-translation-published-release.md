# Published-document release check

The packaged desktop reader at `4af523c7` ran Hy-MT3 7B Q4_K_M using Intel
Vulkan, one passage at a time, in a fresh Library for each document. No English
reference was supplied to Hy. The HTML inputs kept the article headings, prose
and list items, including their inline formatting and links. Site navigation,
newsletter forms, footers and separate translator-note sections were excluded.
The EPUB inputs were locally assembled single-chapter containers with one
paragraph per verse. The archived source editions supplied the text.

| Input | Comparison edition |
| --- | --- |
| [La venta de software libre](https://www.gnu.org/philosophy/selling.es.html) | [Selling Free Software](https://www.gnu.org/philosophy/selling.en.html) |
| [Pourquoi le logiciel libre a besoin d'une documentation libre](https://www.gnu.org/philosophy/free-doc.fr.html) | [Why Free Software Needs Free Documentation](https://www.gnu.org/philosophy/free-doc.en.html) |
| Jonah 4, Spanish Reina-Valera 1960 | King James Version, Jonah 4 |
| Ruth 1, French APEE | King James Version, Ruth 1 |

[Chapter texts and independent English edition](https://github.com/thiagobodruk/bible/tree/4c8b8a4a7bd75fee381e1b55523b152191d6a1a5/json).
The GNU articles translate back into their published English originals. The
chapter editions can render the underlying text differently. Grade the English
against the actual Spanish or French when editions diverge. Familiarity with
these published texts is possible. No private Library document was used.

An AI reviewer reads every saved block in order, checking who acted, modality,
negation, quantities and continuity, then checks the source and English scopes
of links, bold and italics. A material failure changes a proposition or loses
required meaning. A precision or fluency issue is recorded separately. A
retained original counts as undelivered. Block numbers below are one-based
and include headings; the importer-generated duplicate book title is counted
separately from the chapter.

## Spanish HTML

Baseline blocks 1–4 and 6–26 and 28–29 passed the material-meaning check.
Block 27 translates the Spanish objection to complaining about a price as
“it is not lawful to complain.” In the surrounding discussion, GNU is telling
the seller to accept the market's decision. The published English confirms
that advice. Count the suggestion of a legal prohibition as a material error.
Block 5 stayed in Spanish with `unsupported-source`; two title/term spans
used the ordinary HTML `cite` tag. The other ten link destinations and six
explicit emphasis spans had the intended English scope, including the nested
link in the introductory italic line and the contrast about paying a fee.

The reader can represent an attribute-free inline citation using the same
numbered italic marker as other emphasis. Restoration clones the source
element, so the final document can retain its semantic `cite` tag. Missing
markers still refuse the draft. Attributed citations remain outside this
change. A native regression covers two citations, a missing marker with an
untouched source, and a protected citation.

## French HTML

All 20 blocks were delivered. Blocks 5 and 16 changed the key term
*privateur* to “private” where the subject is proprietary, freedom-restricting
manuals. Block 5 can suggest private ownership of publishers; block 16
asks about a different category of manuals. Other paragraphs translated the
same term correctly. Blocks 1–4, 6–15 and 17–20 passed material meaning.
Block 3's “not easily accessible” is loose for a manual the author found
difficult to read. In block 16 “most” matches the French even though the
English edition says “some.” The permission to copy and modify, commercial
redistribution, technical-content condition and distinction between freedom
and price survived. All five links kept their intended phrases or note
label; the foundation name and “technical” retained their styles.

## Spanish EPUB

All eleven verses and both titles were delivered. Verses 2 and 8 fail material
meaning. The narrative “Y oró” makes Jonah the one praying; the saved draft
opens “You prayed.” The east wind becomes a southerly wind. Verses 1, 3–7
and 9–11 pass material meaning. Verse 5 adds a tent to the act of camping,
and verse 10 switches from “gourd” to “squash” for the same plant. Verse 9's
question follows the Spanish edition even though the KJV phrases it differently.
The direction, the speaker and the final count of over 120,000 were graded
separately. The verse text has no inline styles or links.

## French EPUB

All 22 verses and both titles were delivered. Verses 1, 2 and 6 repeatedly
rendered the country or countryside of Moab as wilderness. Verse 8 changed a
blessing into an assertion that the Lord was already treating the women kindly.
In verse 10 the women spoke “to him,” although the addressee was Naomi.
Verses 3–5, 7, 9 and 11–22 passed material meaning. The opening “Or” in verse
3 is a poor rendering of a French narrative transition; the death itself is
clear. The sons' names alternate between source spellings and English forms.
The names and glosses in verse 20, the vow in verses 16–17 and the barley
harvest in verse 22 survive. The verse text has no inline styles or links.

## Packaged baseline on Intel Vulkan

| Document | English / all blocks | Retained | English blocks with a material error | Seconds |
| --- | ---: | ---: | ---: | ---: |
| Spanish GNU article | 28/29 | 1 | 1 | 149.2 |
| French GNU article | 20/20 | 0 | 2 | 126.2 |
| Spanish EPUB chapter | 13/13 | 0 | 2 | 52.1 |
| French EPUB chapter | 24/24 | 0 | 5 | 94.7 |

The 10 materially wrong English blocks include three occurrences of the same
geography error. Counts include headings, which were typically easier; they
are descriptive counts for these documents. Both EPUB chapters were saved in
full English despite changes to actors and facts.

## Targeted context trial

The [experiment runner](../scripts/experiments/compare_possessive_context.py)
uses the same Q4 model and fixed seed for plain versus one preceding source
paragraph, marked as context only. Four matched controls change Jeanne to
Pierre or Elena to Pablo while holding the target paragraph fixed. Two
additional cases replay Jonah 4:2 and Ruth 1:10 from the source chapter XHTML
using `--chapter FILE VERSE`. Assess both the requested referent and the rest
of the passage. This standalone GPU experiment never edits a saved draft.

| Target in context | Plain | Preceding paragraph supplied |
| --- | --- | --- |
| Jeanne's clock | Wrong brother | Correct brother; “chimed” becomes “ticking,” changing what stopped working |
| Pierre's clock | Pass | Pass, “ringing” |
| Elena's repair | Correct brother, broken dock | Pass, her brother and broken spring |
| Pablo's repair | Wrong brother, broken dock | Pass, his brother and broken spring |
| Jonah praying | “You prayed” | Pass, “he prayed,” with the remainder of the prayer preserved |
| Women addressing Naomi | “to him” | Still “to him”; the preceding verse contains a husband and feminine pronouns but does not name Naomi |

This is four whole-passage passes with context versus one without. The cases
were selected to expose the ambiguity and do not evaluate automatic triggering.
A referent-only score would miss the newly introduced clock error. Keep this
prompt experimental. Before enabling it, use unseen passages with competing
actors, including cases where the baseline was already right, and grade the
whole paragraph with hidden arm labels.

## Rebuilt desktop replay and decision

The rebuilt Debian package saved 29/29 blocks in English in the full Spanish
article replay (161.8 s). Block 5 restored two actual `cite` elements around
“free” and “free software.” Both senses of free and the permissions to run,
study, modify and redistribute survived. Translating the Spanish term as well
as its parenthetical English gloss makes the phrase repetitive. The 28 other
blocks matched the baseline text and markup, excluding section numbers that
shifted when block 5 entered the English index. The legal-sounding rendering
in block 27 remains. Only the affected article was regenerated after the fix.

Ship the citation change for reviewable English drafts. Keep source comparison
and the partial-result count visible. Neither a completed job nor fully
restored links establishes that the speaker, strength of an instruction or
direction was translated faithfully.

## Fresh competing-actor trial

Twelve newly authored cases used one loaded Hy-MT3 7B Q4_K_M on Intel Vulkan
with one slot, the same prompt pair and seed 42. Eight passages formed four
matched pairs. Within each pair the target was identical and the preceding
paragraph switched which person owned an object, signed or received a call.
Two explicit-actor controls and two deliberately unresolved attributions tested
whether context would override an already adequate target. The expected actor,
action, qualifications and marked phrase were written before inference. Each
AI grade used the source paragraphs and anonymized English outputs identified
by hashes; seed, arm and timings were hidden until grades were assigned.
Identical outputs within a case received the same grade. The reviewer authored
the cases, so the grading was arm-blind but not independently replicated.

| Whole passage, initial 12 | Plain | With preceding paragraph |
| --- | ---: | ---: |
| Spanish | 3/6 | 4/6 |
| French | 1/6 | 4/6 |
| Total | 4/12 | 8/12 |
| Total request time | 35.1 s | 35.3 s |

Four drafts improved, four already-correct drafts remained correct, and four
failed with both prompts. The repairs were Marc's bicycle, Clara signing the
next day, Paul's telephone callback and Victor returning tickets rather than
merely giving them. In the two notebook passages, context repaired the owner,
but the physical archive became a file in both arms. In Lucie's case, context
still assigned her bicycle to a man. Anna's scheduled phone call still had a
male recipient. Both unidentified-author/depositor controls preserved uncertainty.
All 24 completed outputs preserved the supplied marker IDs, structure and the
intended marked phrase. This includes placeholder links; the standalone runner
does not exercise link destination restoration or desktop saving.

Reproduce with the [paired runner](../scripts/experiments/compare_possessive_context.py)
and `--port PORT --panel` followed by the [frozen panel](../src-tauri/tests/fixtures/translation/seed-trial/competing-actors.json).
The [per-arm grades and English text](../src-tauri/tests/fixtures/translation/seed-trial/competing-actor-grades.json)
record the evidence for each decision. Short local timings exclude loading;
the four matched pairs are correlated observations.

### Additional controls and release decision

Since only four plain drafts in the first panel passed, a second batch was
authored after grading it. Six fresh passages supplied an explicit actor in
the target and a potentially distracting preceding paragraph. The criteria
were frozen before the second run and outputs were graded with arm labels
hidden. Plain passed 6/6; context passed 5/6. In the crate case, the plain
draft says the crate remained in the hallway; context says Sarah stayed there.
The French pronoun is grammatically compatible with both, but the immediately
preceding request to move the full crate and the predeclared criterion favor
the crate. This is a context-sensitive grade. Both arms preserved all six
emphasis spans. [Controls](../src-tauri/tests/fixtures/translation/seed-trial/explicit-actors.json)
and [outputs with grades](../src-tauri/tests/fixtures/translation/seed-trial/explicit-actor-grades.json).

Across both batches, 4 of 8 initially failing passages were repaired and 1 of
10 initially correct passages regressed (10/18 plain versus 13/18 with context).
Keep the ordinary desktop prompt. A next experiment should test whether a
source-only rule can identify unresolved references **before** generation.
Freeze the rule on this panel, then use unseen continuous prose and charge it
for missed repairs, unnecessary context and any newly damaged whole passages.
This benchmark supplied passage boundaries and neighboring text by hand; it
does not establish that an automatic selector would produce the measured gain.

The [frozen selection rule and held-out results](offline-translation-context-routing.md) evaluate this decision on two continuous chapters and measure input headroom.
