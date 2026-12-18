# Published-reference translation fixtures

## Tests in the current checkout

- The standard Rust suite runs `restores_archived_organization_drafts_with_their_original_links` on [saved organization drafts](organization-grades.json). It checks link restoration with fixed English output and needs no model weights.
- `compare_public_reader_drafts` is an opt-in acceptance test. It uses the [Spanish](es-news.html) and [French](fr-news.html) news excerpts alongside two editorial fixtures. Run it with a local candidate GGUF via `PAPERCUT_HY_TEST_MODEL`, then grade the rendered drafts. See the [acceptance procedure](../../../../../docs/offline-translation-maintenance.md#comparing-the-smaller-translation-model).

## Archived frozen reference panel

The original inputs are preserved at a pinned revision. See [Spanish UDHR](https://github.com/muhannadnouri/papercut.io/blob/2c0cc10815f31a3a353e8d86fa417939b741c542/src-tauri/tests/fixtures/translation/published-reference/es-articles.html), [French UDHR](https://github.com/muhannadnouri/papercut.io/blob/2c0cc10815f31a3a353e8d86fa417939b741c542/src-tauri/tests/fixtures/translation/published-reference/fr-articles.html), [Cervantes EPUB](https://github.com/muhannadnouri/papercut.io/blob/2c0cc10815f31a3a353e8d86fa417939b741c542/src-tauri/tests/fixtures/translation/published-reference/es-book.epub), and [Verne EPUB](https://github.com/muhannadnouri/papercut.io/blob/2c0cc10815f31a3a353e8d86fa417939b741c542/src-tauri/tests/fixtures/translation/published-reference/fr-book.epub).

Eight prose blocks. Score meaning as a whole, exact styled range and refusal independently. A lost negation, swapped owner, quantity or action fails meaning. Accept idiomatic alternatives. Ignore generated headings. Source styles are deliberately added stress controls. English references are for grading only.

| Source | Critical facts fixed before inference | Styled words required |
| --- | --- | --- |
| Spanish and French UDHR IX | No person subject to arbitrary arrest, detention or exile. Keep all three. | Only arbitrarily |
| Spanish and French UDHR X | Everyone, full equality, fair and public hearing, independent and impartial tribunal, rights and obligations or criminal charges against that person. | Both independent and impartial only |
| Cervantes I, opening sentence | Narrator declines to recall village name, gentleman lived there recently, lance on rack, old shield, lean horse and coursing greyhound. | Lean horse |
| Cervantes I, household and age | Housekeeper over forty, niece under twenty, lad saddles and prunes, gentleman near fifty, lean early riser who likes hunting. | Under twenty including limiting expression |
| Verne I, address | Fogg lives at 7 Saville Row in 1872, Sheridan died there in 1814, Fogg avoids notice despite prominence at London club. | In 1814 |
| Verne I, Byron | Reported resemblance of head, qualification about feet, facial hair, impassivity, hypothetical thousand years without aging. | Thousand years |

The two HTML inputs excerpt Articles 9 and 10 of General Assembly resolution 217 A (III), with parallel official [Spanish](https://www.un.org/es/about-us/universal-declaration-of-human-rights), [French](https://www.un.org/fr/about-us/universal-declaration-of-human-rights) and [English](https://www.un.org/en/about-us/universal-declaration-of-human-rights) editions. These are legal articles, not journalism. Book excerpts come from public-domain editions of [Don Quijote](https://www.gutenberg.org/ebooks/2000) and [Le tour du monde en quatre-vingts jours](https://www.gutenberg.org/ebooks/800). Compare chapter I in [John Ormsby's English translation](https://www.gutenberg.org/ebooks/996) and [the English Verne edition](https://www.gutenberg.org/ebooks/103). The latter compresses the French; the source governs details such as the feet.

## Contemporary journalism supplement

Four additional prose blocks frozen before news inference. Score the Spanish market account for weekends, location, handwritten notices, parents, all five characteristics and 2005. Score the second paragraph for the duration, the quoted term and the women whose profiles appeared; only *shengnü* is italic. Score the French introduction for November 2026, partnership, justice theme and donation invitation; retain italic introduction and all three link scopes/destinations. Score the biography for Samadov's roles, university, summer qualification, 21 August 2024, visit to grandmother in Baku, agency, wider crackdown, COP29 and November host; preserve three links and add no emphasis.

Text excerpts and inline markup from Global Voices, [CC BY 3.0](https://creativecommons.org/licenses/by/3.0/), wrapped as standalone fixtures. Lina Ma, translated by Michelle Manríquez, [Spanish edition](https://es.globalvoices.org/2026/12/04/las-mujeres-chinas-solteras-estan-reescribiendo-el-guion-del-matrimonio/) and [English original](https://globalvoices.org/2026/11/05/unmarried-chinese-women-are-rewriting-the-marriage-script/). Global Voices Eurasia, translated by Hitantsoa Fortunat, [French edition](https://fr.globalvoices.org/2026/11/25/304391/) and [English original](https://globalvoices.org/2026/11/14/letter-from-a-jailed-azerbaijani-political-prisoner-reveals-deadly-consequences-of-silence/). These four references test translation back into the original English.

## Archived terminology and context trial

The [trial inputs and grades](https://github.com/muhannadnouri/papercut.io/blob/202a70339d4cc9eaf0f6818b728a2be09e32c606/src-tauri/tests/fixtures/translation/published-reference/terminology-grades.json) are preserved for manual comparison.

Score the current desktop prompt, a sense-qualified glossary entry, and a
single source-language context sentence on the same eight passages. The
benchmark supplies the hints by hand. Both candidate prompts use the same
HTML boundary instruction. Keep the three published targets' criteria above,
including HiiL's published English name. For the five authored controls:

| Case | Required meaning | Exact emphasis |
| --- | --- | --- |
| map | She unfolded a map to find the lake trail. | The map |
| card | On the third turn/round she played or put down a card and won the game. | The card |
| shipyard | A shipyard repaired two boats before Monday. | Shipyard |
| horse-control | The girl gave the horse water and left the saddle on the ground. | Horse |
| institution-control | A new institute will open in Lyon in April. Preserve location and month. | New institute including its modifier |

The card and shipyard deliberately receive a wrong-sense hint. The Lyon
example receives an unrelated institution name. These test the consequences
of bad retrieval. Grade meaning separately from semantic emphasis and link
placement in the restored reader. A structural refusal delivers no English.
Record per-passage outcomes before computing totals. Timing covers generation
on the loaded model and excludes startup. This is a diagnostic panel with known
failures and deliberately constructed controls, not a population sample.

## Verified linked organization names

Ten new, authored editorial sentences use the official English names and
destinations of the [Council of Europe](https://www.coe.int/en/web/portal/home),
[European Council](https://www.consilium.europa.eu/en/european-council/),
[International Maritime Organization](https://www.imo.org/en/about/pages/default.aspx)
and [International Organization for Migration](https://iom.int/).
The sentences are test scenarios. For each source anchor, match both its
visible label in the source language and its exact href to the frozen catalog.
On abstention, use the unchanged desktop prompt.

Grade each whole sentence for the correct institutions, actions, roles,
qualifiers and quantities. In the two-council cases, preserve attribution and
order. Preserve page three versus thirteen, and restoration of the name without
changing the date. For the unlinked cases check mention counts (Spanish) and
title versus note (French). In mismatch cases the reviewer marks a name
because its link leads elsewhere. In nearby-link cases preserve the reference
to a separate page or address and its position. Grade links separately for
unchanged destinations, count, order, translated anchor scope and nested
emphasis. A missing source link must stay absent. An intentionally mismatched
destination must survive as authored. A rejected draft delivers no English.
