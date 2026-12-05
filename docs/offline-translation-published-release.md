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

## Four unseen documents after formatting-review recovery

The desktop Debian package built from the changes in `ec1bfa1a` translated one
complete article and one complete chapter per language on the Core Ultra 5 325.
Each job started in a fresh Library with Hy-MT3 7B Q4_K_M, Intel Vulkan and
one passage at a time. Timing runs from **Run Translation** to the saved-draft
notice. The model was already installed. The grader compared the saved reader
HTML with the source in reading order, checking missing claims, changed
meaning and which words carried each emphasis span. This was an AI review.

The Spanish article was MDN’s [¿Cómo funciona Internet?](https://developer.mozilla.org/es/docs/Learn_web_development/Howto/Web_mechanics/How_does_the_Internet_work)
(April 16 revision). The French article was [Comprendre les noms de domaine](https://developer.mozilla.org/fr/docs/Learn_web_development/Howto/Web_mechanics/What_is_a_domain_name)
(November 17 revision). The HTML inputs included the title, introduction,
tables, examples and all article sections. Site navigation and contributor
footers were excluded. Relative web URLs were resolved against the original
page. Both articles were themselves translated from English.

The EPUB inputs were [Don Quijote, part I, chapter V](https://www.gutenberg.org/ebooks/2000)
and [Candide, chapter X](https://www.gutenberg.org/ebooks/4650). Single-chapter
EPUBs retained the publisher's XHTML, local stylesheets and inline markup.
The Spanish edition styles its two verse quotations with a CSS class.
Preliminary chapter runs omitted the linked stylesheets and were excluded
from the grades. These four texts were held out from our pipeline work.
Previously published text may have been present in model training.

| Input | Source words | App units translated / total | Source words in retained text | Seconds to save | Input SHA-256 prefix |
| --- | ---: | ---: | ---: | ---: | --- |
| Spanish HTML | 1,317 | 33/41 | 186 | 160.0 | `84a095f39becba8f` |
| French HTML | 1,520 | 41/63 | 405 | 170.1 | `ec4f08f0678262d2` |
| Spanish EPUB | 1,629 | 26/27 | 13 | 212.8 | `2a38e7067b7760ee` |
| French EPUB | 658 | 5/6 | 16 | 82.1 | `9bcdf8d2c90537ca` |

App units include headings and retained text fragments. A table cell containing
a link can contribute multiple fragments. Word counts use whitespace-separated
reader body text, including code, with review labels and image descriptions
excluded. They indicate how much visible text was kept, without measuring
English accuracy.

**Spanish article.** The English preserved the ten-computer example, its 45
cables, and the distinction between the internet and the Web. In the closing
comparison of intranets and extranets, *Ambas* (“both”) became “Embassies,”
adding an organization the source never mentions. The English also called a
switch “switch or switch,” losing the source's Spanish/English terminology
distinction. Two entire paragraphs explaining IP addresses and domain names
remained in Spanish. Both contain inline code. The four introductory table
cells accounted for another six retained text fragments. All 20 link
destinations and all 15 emphasis elements survived. Twelve marks were in
English and emphasized the intended concepts, with one extending from
“Internet” to “the Internet.” Three remained in Spanish. The nine Spanish
image descriptions also remained in Spanish outside the passage counter.

**French article.** The draft preserved how renewal priority works and why a
DNS server requests updated information. It reversed the article's intended
comparison between remembering a domain name and typing a numerical IP
address. The French comparison contains an extra *que*, but the introduction
and following example make its direction clear. It also rendered DNS
refresh as “DNS Flush” and used “registry” for *bureau d’enregistrement*
(registrar). Seven whole prose blocks stayed in French, including the first
step of the DNS lookup and the cache-miss step. Fifteen other retained
fragments came from table cells, definition terms and command transcripts.
The transcripts should remain literal. All 19 link destinations and nine
emphasis spans survived. Eight marks carried the intended English wording;
the ninth surrounded the already-English term *Top-Level Domain* in a
retained definition. The French diagram description stayed French and the
other description was already English.

**Spanish chapter.** All 25 narrative and dialogue paragraphs received English.
The chapter heading stayed Spanish because it contains an empty anchor with a
destination ID. The generated book title was counted separately. The sequence
of rescue and return home survived. The draft changed the breastplate
(*peto*) to “breeches,” called the same giants first “ruffians” and then
“sorcerers,” and left *Sepa* in the niece's address to the barber. These are
errors in passages recorded as translated. Chromium computed italic styling
on both publisher verse paragraphs; both had lost their italics in the
imported Spanish reader, before Hy ran. Import metadata recorded
`unsupported-selector`. The English also displayed both in plain text.

**French chapter.** All four prose paragraphs, including the bibliographic
note, received English. Its anchored chapter heading remained French. The
draft kept the horse sale, itinerary, appointment and shipboard conversation.
It rendered *pistoles* (coins) as “pistols” in a passage about stolen money
and *soixante et douze quartiers* as “sixty-two coats of arms,” changing both
the number and the meaning of Cunégonde's claim about her ancestry. All three
italic spans in the note were on the intended title words in English. The
reference number and the note text remained in order.

**Release decision.** Offer an English reading draft with source comparison.
Every tested document had an English version saved; every version still
contained source-language text and at least one material meaning error. Among
accepted passages, the review found local dropped distinctions and wrong
claims, rather than a missing narrative paragraph. None of the four used the
simplified-emphasis fallback. This panel therefore measures the ordinary
packaged pipeline on these inputs and cannot establish a general success rate
for that fallback.

**Next experiment.** Nine retained prose blocks across the articles contained
inline code. Preserve short code literals as immutable source-owned elements,
translate their surrounding sentence once and verify each restored literal,
its order, punctuation and formatting. Replay those nine blocks and fresh
controls with repeated literals, links and negation. Leave entire command
transcripts intact. Separately test preserving an empty chapter anchor at
its original boundary while translating the heading; both chapters exposed
this case. Neither change addresses the wrong English word or number in an
otherwise accepted passage.

## Short inline code in the retained MDN blocks

The native experiment replayed the two Spanish paragraphs and seven French
paragraphs or list items above, then four new controls. The controls covered
repeated identifiers, identifiers that are also ordinary words, negation and a
code element inside a link. Each arm used one whole-block generation with the
desktop prompt and sampler on the Core Ultra 5 325, Hy-MT3 7B Q4_K_M, Intel
Vulkan, seed 42. Only the representation of the literal changed. The first
arm showed its source text inside a numbered code element. The second showed
an opaque token such as `PC_LITERAL_2` inside the same element.

The test accepted only short, single-token code in ordinary prose. It checked
each marker's identity, order and nesting, copied literal text and element
attributes from the source, and compared punctuation and word boundaries on
both sides. It also checked the number of literal occurrences in the complete
visible text. Both French command transcripts stayed intact without inference.
The wording and scope grades below come from a bilingual AI review.

| Literal sent to Hy | MDN blocks restored | MDN literals restored in place | Controls restored | Controls’ literals restored in place |
| --- | ---: | ---: | ---: | ---: |
| Source text | 7/9 | 9/12 | 1/4 | 2/8 |
| Opaque token | 8/9 | 10/12 | 4/4 | 8/8 |

**Meaning.** Six of the seven accepted MDN drafts in the visible-text arm
preserved the claims. The long French passage changed the human problem
of memorizing addresses into a storage problem. The masked arm preserved
the claims in all eight accepted MDN passages, including the direction of
the cache-miss query and the source's printed IPv4 range of 0 to 225.
Both arms produced the awkward “a IP address public.” The masked arm also
produced “databases of servers whois.” The intended entities remained
recognizable. The Spanish *Internet Protocol* and *Protocolo de Internet*
remained separately emphasized as in the source. All accepted links and
emphasis spans covered the intended wording.

**Controls.** With visible literals, Hy translated `verde`, `nord`/`sud`
and `non` inside their code elements. Validation caught all three blocks.
With masking, the four accepted controls preserved the identifiers, their
individual occurrences, link destinations and negation. The last French
control permits two readings of *ne ferme pas la fenêtre*. Hy interpreted
the log as the subject of both verbs. This example verifies the retained
negative, but does not resolve an ambiguous instruction.

**Punctuation.** Both arms placed “there” between `whois` and its period in
the command introduction. This is a plausible rendering of French *y*,
but the gate retained the source. With visible literals it also declined
the grammatical English phrase “whois server databases” because “server
databases” separated the identifier from its original opening parenthesis.
The masked arm accepted the awkward French word order in that passage. It
also preserved a French-style space before a colon in another passage.
A punctuation match still requires an English reading-quality check.

**Release decision.** Keep masking in the native experiment. The four authored
controls distinguish the two representations, but were reused across arms.
The next check should freeze the masked rule, test unseen minimal pairs that
shift the referent while keeping literal order and punctuation, and compare
code styling and links in the live and reopened readers.

To reproduce, point `PAPERCUT_TEST_MDN_DIR` to the directory containing the
four public `es-news` and `fr-news` HTML inputs and saved drafts. Set
`PAPERCUT_HY_TEST_MODEL` to the local GGUF path and run the ignored Rust test
`replay_immutable_code_panel` with `--features native-translation-llama`.
Set `PAPERCUT_TEST_LITERAL_ARM=masked` for the opaque-token arm and unset it
for the visible-text arm. Each run requires Intel Vulkan and prints each
public input, raw draft and restoration outcome.

## Packaged chapter heading recovery

Papercut now restores an empty destination anchor at the start or end of a
chapter heading after translating the heading text. The model receives the
words, while the app retains the exact destination on its original edge.
An anchor inside the title can mark a particular word. Such anchors still
require exact placement, as do nested anchors and destinations in ordinary
paragraphs.

The packaged Intel Vulkan replay of *Candide*, chapter X, increased coverage
from 5/6 to 6/6 passages. The English heading names all three travelers, their
distress, their arrival at Cadiz and their embarkation. Its destination
`ch0-chap10` survived. The other passages and all three italic spans had the
same text as in the earlier run. The previously documented mistranslations
of the coins and Cunégonde’s ancestry therefore remain.

For *Don Quixote*, chapter V, coverage increased from 26/27 to 27/27. “Where
the narrative of our knight's misfortune continues” conveys the Spanish
heading, and its original destination `ch0-id_1_v` appears once. All other
passages had the same text as before. The two lines of verse still display
in plain text because their publisher stylesheet lost its italics on import.
Both chapter jobs produced one saved English draft each. These counts measure
coverage; the earlier sentence-level quality findings still apply.

A separate packaged French HTML check opened the live dialog, read a retained
inline identifier with its code styling, closed the dialog with Escape and
reopened it during the same job. On completion the saved reader opened with
the matching passage. A separate Spanish chapter run cancelled after the
first two live passages and left no saved English document.

In a paired packaged WebKit check with the same French HTML control, frame
intervals during passage arrival had a 12 ms median and a 13 ms 95th percentile
with typing enabled and disabled. The longest sampled interval was 82 ms with
typing and 57 ms without it. The jobs finished in 18.2 and 16.7 seconds,
respectively. One run in each condition cannot isolate the effect on translation
throughput. The Chromium regression also checks visual order across line wraps
in a right-to-left application layout, combining accents, emoji, and immediate
display when reduced motion is enabled.

## Independent inline-code holdout

**Keep masked inline-code recovery experimental.** On the Intel Vulkan GPU,
Hy-MT3 7B restored 2 of 22 passages from four fresh technical articles and
all four authored controls. The shipped planner kept all 26 in the source
language. The frozen masked rule declined the other 20 article passages
before generation. No inference retry would change those eligibility decisions.

| Published selection | Passages | Accepted English | Inline code occurrences restored |
| --- | ---: | ---: | ---: |
| Spanish MDN, Array.isArray | 5 | 1 | 4 |
| French MDN, Number.isInteger | 5 | 1 | 2 |
| Spanish Python tutorial, control flow | 6 | 0 | 0 |
| French Python tutorial, data structures | 6 | 0 | 0 |
| Authored Spanish and French controls | 4 | 4 | 8 |

We selected all five code-bearing paragraphs in each MDN article and six
specified paragraphs from each Python chapter. We passed each excerpt's
authored HTML through Papercut's fresh HTML preparation before testing.
These were local HTML excerpts with no publisher base URL. Relative web links
could lose their destination during import. The results measure these passages,
not full-document coverage or the accuracy of either language overall.
[Spanish MDN](https://developer.mozilla.org/es/docs/Web/JavaScript/Reference/Global_Objects/Array/isArray) ·
[French MDN](https://developer.mozilla.org/fr/docs/Web/JavaScript/Reference/Global_Objects/Number/isInteger) ·
[Spanish Python tutorial](https://docs.python.org/es/3.13/tutorial/controlflow.html) ·
[French Python tutorial](https://docs.python.org/fr/3.13/tutorial/datastructures.html)

**Meaning and omissions.** A bilingual AI review found the intended technical
claim in both accepted article passages. The Spanish draft recommends
`Array.isArray` over `instanceof` for checking across frames. Its wording
“is more recommended” and “works through” is awkward. The French draft keeps
both outcomes in the correct order. An integer yields `true`, otherwise `false`.
All four controls preserved the changed relationship. The two Spanish sentences
kept the action order. In one, `dos` writes before `uno` reads. In the other,
`dos` reads before `uno` writes. In French, copying
`nord` to `sud` and replacing `nord` with the contents of `sud` yielded
opposite directions, as intended. Both retained the instruction to preserve
the source. None of these six drafts omitted a claim. The 20 refusals remain
untranslated and count against coverage.

**Reader check.** We fed the six restored English blocks through an isolated
packaged desktop job as reader fixtures. The ordinary job retained those
code-bearing blocks, allowing their exact markup to pass through both the live
dialog and the reopened saved reader. All 14 code occurrences appeared in
order with monospace styling. Both readers preserved the two italic action
phrases, two bold warning phrases and all four link labels and destinations.
Live links expose their destinations as read-only hints. Saved links use
anchors. This verifies presentation and persistence separately from the
experimental translator; the masked rule ran only in the native replay.

**Next engineering test.** Every selected Python passage had a publisher
`span` inside `code`. On a separate DOM, unwrapping only attribute-free spans
whose children were all text made three of those 12 passages eligible (one
Spanish and two French). This diagnostic never sent the altered passages to
Hy. Test those three first, alongside negative controls for IDs, language,
emphasis and links. Keep the original code subtree for restoration. Fifteen
of the 20 refused article passages also contained an anchor whose relative
destination was missing after local import. Those causes overlap. Resolving
a relative link would require a trustworthy source URL.

**Reproduction.** Save the four pages linked above into a local directory as
`es-array.html`, `fr-number.html`, `es.html` and `fr.html`, respectively.
Set `PAPERCUT_TEST_HOLDOUT_DIR` to that directory and `PAPERCUT_HY_TEST_MODEL`
to the 7B GGUF. Run the ignored native test `replay_masked_code_holdout` with
`--features native-translation-llama -- --ignored --nocapture`. The replay
prints the prepared source, raw masked draft and restoration outcome. Its
fingerprint checks the selected article markup against the evaluated snapshot.

## Translating the three passages with plain spans inside code

**Decision. Keep this experimental.** All three previously ineligible Python
tutorial passages produced English on Hy-MT3 7B with Intel Vulkan. The existing
punctuation check declined all three. The projected article coverage therefore
stays at 2/22. A separate replay of the frozen baseline reproduced all 26 prior
records exactly, including drafts, restored markup and refusals.

| Passage | Meaning review of Hy’s draft | Reason Papercut kept the original |
| --- | --- | --- |
| Spanish pattern matching (`es-3`) | Correctly explains comparing one value against constants or checking its type or attributes. The reference label still means “The match statement.” | Spanish ends the sentence with the identifier in *la sentencia* `match`. English puts “statement” after `match`, moving the period one word away. |
| French mutable lists (`fr-9`) | The source says the methods **display** no return value and return `None`. Hy says they **do not return** a value, then says they return `None`. The footnote marker survives, but the technical distinction is lost. | English inserts a serial comma after `remove`. The punctuation check caught that edit. It did not detect the change in meaning. |
| French list comprehensions (`fr-14`) | Preserves the mandatory first `for`, the optional later clauses, their order and the inequality condition. The opening “comprehension list” is awkward terminology. | English uses “a `for` clause, then … `if` clauses.” Prose now separates the literals from punctuation that immediately followed them in French. |

All ten identifier occurrences reached the identity and order checks. The grades
above are a bilingual AI review of the generated drafts. No new English passage
qualified for saving or for comparison in the packaged reader.

**Markup controls.** The experiment flattens only attribute-free, text-only
spans directly inside code in a separate planning DOM. After validation it
restores the original code element for each occurrence. A positive control
verified exact restoration of two identical identifiers with different internal
span boundaries. A duplicated token was rejected. Eight mixed-passage controls
verified that a second protected span prevents accepting the whole passage,
including spans with IDs, language, links, bold, italics, classes, inline style
or nested spans. The source DOM stayed intact in each case.

**Next experiment.** Replay the stored drafts against a candidate check that
permits a translated noun between an identifier and sentence punctuation.
Pair good examples with drafts that attach the identifier to a different
clause, move a note or change a condition. Keep token spelling, occurrence
order, link ownership and note labels fixed. Score meaning separately, using
the French return-value error as a known bad draft.

**Reproduction.** Use the same snapshots, GGUF and ignored holdout test as
above. Set `PAPERCUT_TEST_LITERAL_ARM=transparent-spans` for this trial.
The replay checks the full article fingerprint and selects only the three
newly eligible passages. Unset the variable to replay the frozen baseline.

## Saved-draft replay with a noun after inline code

**Decision. Keep the desktop gate as shipped.** The candidate recovered 0/3
saved Hy drafts. It also newly accepted two meaning-changing controls. The
replay uses the exact source and masked output from the three-passage Intel run
and makes no inference calls.

The test allows one adjacent English noun (`statement`, `clause`, `function`,
or a plural form) between a code element and its original period, comma,
semicolon or colon. The noun and punctuation must be in the adjacent plain
text node. The remaining spelling, occurrence, link and marker checks still run.

| Saved output | Strict check | Candidate check | Explanation |
| --- | --- | --- | --- |
| Spanish pattern matching | Punctuation refusal | Punctuation refusal | The actual draft says “the `match` statement useful.” Both “statement” and “useful” intervene before the period. |
| French list comprehension | Punctuation refusal | Literal-count refusal | Allowing “clauses” resolves the punctuation mismatch. The later prose “if they are not equal” adds another visible occurrence of `if` to the total, although all five marked identifiers are correct. |
| French mutable lists | Punctuation refusal | Punctuation refusal | Hy inserted a serial comma. Separately, “do not return a value” contradicts “they return None.” |

**Contrast cases.** Two authored, faithful paraphrases passed the candidate
and failed the strict check. One ended with “benefit from the `match` statement.”
The other expressed inequality as “when the elements are unequal.” These
paraphrases measure what the check accepts; they were never produced by the
model. The candidate also accepted a change from “same value” to “different
value” and an instruction to disable `match` in a different clause. Both had
identical code spelling, order and adjacent punctuation to the good paraphrase.
Both checks rejected deleting or changing the period and moving the list
methods' note to the claim about all mutable data structures. Removing the
serial comma from the bad French draft let its incorrect return-value claim
through **both** checks. Putting the correct claim back also passed both.

**Reproduction.** Run `cargo test --offline --locked --manifest-path src-tauri/Cargo.toml --features native-translation-llama --lib replay_punctuation_on_saved_drafts_and_contrast_cases`.
The fixture contains three published Python tutorial excerpts and their saved
masked English drafts. Nine authored comparisons exercise the two checks
against the same text.

**Next experiment.** Test the 15 previously refused article passages that
contained relative links lacking a destination after local import. Compare a
copy with a verified publisher URL against one without a known base. Grade
resolved destinations, link wording and passage eligibility separately. Some
of those passages also contain unsupported code markup, so restoring a URL
alone may still leave the passage in its original language.

## Relative links with a known publisher page

**Decision.** Keep the exact publisher page URL when an import can supply it
reliably. In a paired replay of 15 previously refused passages, this restored
all 18 missing link destinations in the source reader. Obtaining English also
required experimental inline-code handling. The shipped planner retained all
15 passages in both conditions.

The replay used the same cached Spanish and French MDN and Python excerpts
from the independent inline-code holdout. Both arms ran Papercut's HTML
preparation. The local-file arm had no publisher URL. The other arm resolved
same-origin relative anchor paths against the exact URL recorded at download,
before sanitization. Expected URLs (including fragments) and visible labels
were independently calculated and pinned along with the local reader markup.
This checks destination identity offline. Remote page availability was untested.

| Reader input and translation check | Correct relative destinations after import | Eligible for Hy | Accepted English |
| --- | ---: | ---: | ---: |
| No publisher URL, masked code with or without transparent spans | 0/18 | 0/15 | 0/15 |
| Recorded publisher URL, masked code | 18/18 | 3/15 | 2/15 |
| Recorded publisher URL, masked code plus transparent spans | 18/18 | 11/15 | 9/15 |

Each eligible passage received one draft on the local Intel Vulkan GPU with
Hy-MT3 7B. The last row includes the three passages already eligible in the
preceding row. Hy received marker IDs for links. The reader supplied the URLs.
The nine acceptances comprise six Spanish passages (two MDN and four Python)
and three French Python passages.

**English quality.** Bilingual AI review found the intended technical claims
in all nine accepted blocks. The Spanish `Array` examples kept the positive
and negative boolean outcomes. The Python loop example preserved iteration in
sequence order and the comparisons with C and Pascal. The French queue example
kept fast insertion and removal at **both** ends. One awkward phrase,
“the statement while,” would read more naturally as “the while statement.”
Two MDN acceptances express nearly the same rule, so this result should not
be read as a general recovery rate.

**Six passages still retained.** Four contain expressions outside the masked
identifier alphabet, including `Array.isArray()`, `range()` and numeric calls.
Two more produced English but failed existing checks. The French integer
example changed a comma to a semicolon at the first boolean literal. In the
French deletion example, the identifier `a` also occurs in ordinary prose,
and the total visible occurrence count changed. The URL treatment alone
cannot resolve either case.

**Reader verification.** The nine accepted English blocks were used as
presentation fixtures in an isolated packaged desktop job. All 11 linked
labels and destinations matched the publisher inventory in the live dialog
and reopened saved reader. All 22 inline code occurrences retained their
text, order and monospace styling. This separately checks the readers using
the experiment’s output. Ordinary desktop translation still retains these
code-bearing source passages.

**Provenance and next test.** Today's file import receives a local file handle
and an optional filename. Neither establishes the original publisher page.
The control preserved a local fragment and an existing absolute link, ignored
an HTML-supplied base, and left a missing or disallowed destination absent.
Supplying a different page on the *same host* resolved a relative path to a
plausible but incorrect address. Next, compare two fresh complete HTML files
(one Spanish and one French) using a recorded page URL and a plain file import.
Include reimport of identical bytes under different page URLs because Papercut currently
keys uploads by the file bytes. Verify reopened and exported destinations before
choosing how to store page provenance.

To reproduce, use the same four snapshots and environment variables as the
independent holdout. Run
`cargo test --offline --locked --manifest-path src-tauri/Cargo.toml --features native-translation-llama --lib replay_publisher_links -- --ignored --nocapture`.

## Complete HTML imports from different page URLs

Two previously unused Python 3.13 tutorial pages exercised the native HTML
importer, on-disk readers, translation save, and portable ZIP writer. Each file
was tested first as a plain file, first with its recorded publisher URL, and first
with a loopback mirror URL. The mirror served the exact downloaded bytes. Only
the experiment supplied a URL to the parser. Desktop file import uses the
plain-file path. A draft containing the source text isolated link persistence
from translation quality.

| Full page, including navigation | Anchors | Path-relative links (in article body) | Correct relative destinations, plain file | Correct relative destinations, publisher URL |
| --- | ---: | ---: | ---: | ---: |
| [Spanish appendix](https://docs.python.org/es/3.13/tutorial/appendix.html) | 68 | 37 (14) | 0/37 | 37/37 |
| [French virtual environments](https://docs.python.org/fr/3.13/tutorial/venv.html) | 54 | 29 (6) | 0/29 | 29/29 |

All 122 labels survived in source order. For example, the Spanish **REPL** and
French **environnement virtuel** labels remained readable in the plain-file
reader, but neither had a destination. The publisher URL restored the glossary
page and the language-specific fragment for each. Each page also contained two
empty hrefs, which remained labels without destinations. All 28 nonempty local
fragment references had matching targets in the exported draft.

**Reopen and export.** In all six runs, reopening the source, reopening the
saved draft, and reading the draft from the ZIP preserved each label and href.
An independent inventory used lxml to read the downloads and Python's
urllib.parse.urljoin to calculate the expected destinations. The ZIP added a
working relative path to the included original HTML, whose bytes matched the
download in every run. That original still contains the publisher's relative
paths. Opening it from the extracted ZIP does not supply the neighboring
publisher pages those paths refer to.

**Duplicate imports.** Each run reimported the bytes with the mirror URL,
publisher URL, and no URL. All 18 reimports returned the original upload ID
and kept its first reader. Importing locally first lost 66 destinations that
supplying the URL later did not recover. Importing the mirror first kept all
66 pointing to the mirror even after importing the publisher copy. Importing
the publisher first kept its destinations on subsequent imports.

**Decision.** A trustworthy page URL is enough to resolve these links at
first import. Before enabling this in desktop, test how a user can add a
verified origin to a local-only import and keep distinct editions from two
known URLs, without silently redirecting existing saved drafts or their
exports. Ordinary file imports cannot infer that origin from a filename.

To replay offline, put the two pinned downloads in an ignored directory as
`es.html` and `fr.html`, set `PAPERCUT_ARTICLE_LINK_DIR` to its absolute path,
and run `cargo test --offline --locked --manifest-path src-tauri/Cargo.toml --features native-translation-llama --lib article_publisher_import_reopen_export -- --ignored`.
The test pins both file hashes and the independent ordered link inventories.
It exercises the native save and export paths without opening a file chooser,
generating model text, or checking external sites for reachability.

### Adding a publisher URL after saving a local draft

The follow-up tested creating a separate reader from the local upload's verified
original bytes when a trusted page URL becomes available. The plain upload keeps
its existing ID. The trial identifies each linked edition by hashing the file
checksum and the complete page URL together. Saving a draft with the same
translation settings then gives each edition its own draft ID.

| Full article | Relative destinations in the earlier local draft | Publisher edition | Mirror edition |
| --- | ---: | ---: | ---: |
| Spanish appendix | 0/37 | 37 publisher links | 37 mirror links |
| French virtual environments | 0/29 | 29 publisher links | 29 mirror links |

Each article used one isolated library. After all three drafts had been saved,
reimporting each edition returned its original ID. Reopening all six source
readers and all six drafts preserved their own link labels and destinations.
Each ZIP preserved its draft's links and contained the byte-identical original.
A separate regression used two pages on the same host in different directories.
Their relative links resolved differently and their local fragment stayed intact.

The current exporter expects an upload ID to equal its original file checksum.
The edition experiment stored the checksum and page URL together, verified that
both matched the edition ID, then ran the existing exact-file check. Swapping
the publisher and mirror records or changing the original bytes caused edition
export to fail. The local draft still exported. The prototype stores a separate
copy of the original for each edition and uses a test-only metadata file.

**Recommendation.** Keep the local draft available and offer a separate linked
copy when Papercut has a trusted page URL. The next step is to exercise an
atomic edition import with persistent provenance, including interrupted
imports, deletion, and library transfer/restore. A URL supplied to this trial
was already trusted. The trial does not establish the origin of an arbitrary
local file or measure translation quality.

With the preceding snapshots and environment variable, run the same Cargo
command using the filter `publisher_trial` and the test argument
`--include-ignored` to exercise both article replays and the same-host regression.

### Desktop decision on external links

The publisher-edition proposal above is closed. Desktop translation uses the
links already present in the imported reader. A destinationless anchor with
only the sanitizer's optional `rel` attribute contributes ordinary text and
can still contain emphasis. Named destinations and semantic note references
retain their existing protections. The English draft never needs to invent a
URL or create a second edition.

On the Intel Vulkan GPU, Hy-MT3 produced English for 3/3 Spanish and 3/3 French
blocks in small reader controls with an unresolved label, a linked report and
a footnote. Separate deterministic tests take HTML through import and draft
rendering, then check the whole sentence, italic label, original URL including
query and fragment, and footnote destination. Reader click tests check both
external confirmation and in-document navigation. This pass measured link
behavior on ordinary prose. The earlier article coverage and meaning grades
are still the evidence for whole documents.

### Pre-PR review against main

Reviewed the feature against local main `481ebcd5` for a desktop reader running
one local document translation. A draft PR is appropriate. The following
items remain before release.

1. **Linux package startup.** The generated Debian executable lists
   `libvulkan.so.1` as a required shared library. The package names WebKitGTK
   and GTK as dependencies and omits the Vulkan loader. On a system without
   the loader, the process cannot start to offer CPU mode. Declare the loader
   dependency and test the installed package on a clean CPU-only system.
2. **Library transfer.** A translated illustrated EPUB is saved as HTML with
   local assets. Library transfer collects image assets only for EPUB entries.
   The receiving library also lacks the translation metadata needed to find
   the original. Test an illustrated draft and source through whole-library
   transfer and restore, checking images, comparison and export. The reader’s
   translation ZIP uses a separate writer.
3. **Translating a draft again.** The reader offers translation for HTML uploads,
   including generated English drafts. Native admission accepts one with a
   Spanish or French source-language choice. A draft produced this way cannot
   export its parent as an exact original. Offer the action on source documents
   and enforce that rule when admitting a new job. Keep retrying an existing
   draft against its original.
4. **Experimental preview ownership.** The environment-enabled single-paragraph
   preview claims a different resource from document generation. Both can
   load the 7B model at once. Retire the standalone preview or acquire the
   document job's exclusive inference reservation before loading it.
5. **Test and runtime boundaries.** The research-only publisher-edition suite
   alone occupies 338 lines and injects alternate identity and export readers.
   With the proposal closed, its historical commit and report can keep the
   evidence. Keep the everyday external-link, footnote, content-integrity and
   untranslated-passage tests on the shipped path. Likewise, the HTML
   emphasis policy's test-only selector and stylesheet models duplicate
   decisions made by the actual stylesheet parser. Exercise that parser
   directly before removing the disconnected types.

Start reading the Rust pipeline in `src-tauri/src/translation/mod.rs`. The
module-level guide follows the actual job from admission to export. Short names
such as `source` and `storage` are meaningful within the translation module.
The larger navigation cost is mixing weight-dependent experiments and runtime
code in the same directory tree. Keep regression cases close to the behavior
they protect, and put archived experiments outside the runtime reading path.
