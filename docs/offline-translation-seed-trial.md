# Hy-MT3 passage quality on the Core Ultra 5 325

## Desktop baseline

Four new, authored Spanish and French controls ran through the Debian package
at `8b3748a3`, one passage at a time on Intel Vulkan. Each contained two body
paragraphs. The HTML articles had one link and one emphasized expression each.
Each EPUB chapter had a single emphasis span crossing a sentence boundary.
EPUB package titles were inherited from the test containers and differed from
the new chapter titles. Each run used its own Library and saved one draft.

| Document | English blocks / total | Seconds to completion | Source-to-saved reading |
| --- | ---: | ---: | --- |
| Spanish dock closure, HTML | 3/3 | 18.5 | Spokesperson requests, judge orders, deadline before Friday, Thursday still eligible. |
| French bridge advisory, HTML | 3/3 | 15.3 | Advice, optional detour, residents' permit and after-eight restriction survive. English ends in a doubled period. |
| Spanish copper key, EPUB | 4/4 | 15.5 | The groom saddles the horse, the mule stays at the gate, and the key is returned. “Guardian” leaves the keeper's gender implicit. |
| French clock, EPUB | 4/4 | 15.1 | Three minutes fast and both clock sentences survive. Jeanne's brother becomes “His brother” in the final sentence. |

Both article links covered the right English phrases with the original
destinations. All four emphasis spans covered the intended words. Seven of
eight body paragraphs passed an AI review for material meaning in context.
These short controlled documents give no estimate of error rates in books.

## Eligible emphasis refusals

Across these four saves and six archived public saves (the four-document
acceptance set and the published news pair), there were two retained blocks.
One had a reference-label refusal and the other's formatting refusal was traced
to French elision at link boundaries. Neither is explained by an otherwise
intact, attribute-free style spanning whole sentences. This count describes
these ten saves only. The older private sample was excluded.

## Candidate selection and weight precision

Use the [frozen seven passages](../src-tauri/tests/fixtures/translation/seed-trial/seed-panel.json)
with [the comparison runner](../scripts/experiments/compare_translation_seeds.py).
Start a local llama-server with Vulkan0, 99 offload layers, one slot and 8,192
context tokens. Run the script with `--port PORT` for Q4, then restart with
Tencent Q8_0 and supply `--seeds 42`. The seed panel includes the published
Galeras paragraph with a request and its matched order control, a French
makeshift-protection warning and four passages from the fresh documents.

The French clock grade uses the chapter to establish the referent of “son frère.”
The generator receives just the individual paragraph, where that referent is
ambiguous. This tests the cost of losing context.

Both arms used the same HTML instruction, temperature 0.7, top-k 20, top-p
0.6, repetition penalty 1.05 and output cap of 1,024. The independent server
is a controlled decoding comparison. Its outputs did not go through desktop
save or the native restoration validator. Screen candidates for a completed
response and the same sequence of XML element names and attributes. Of those
eligible, select the candidate with the highest sum of pairwise character
similarities, breaking ties in baseline order. This preselected, inexpensive
rule tests whether agreement helps when the model can repeat a meaning error.
For grading, group by source and display unique English outputs under hashes
without seed labels. Compare the whole passage, including location, directive
force, quantities, actor and marked phrases.

### Q4 findings

All 21 candidates completed with matching element signatures. Four of seven
seed-42 passages passed whole-passage review, including the genuine order,
the two new articles' opening paragraphs and the horse/mule control. The
three-seed consensus also passed four. Among all three candidates per source
there was no clear fifth pass. All three Spanish request candidates ordered
the evacuation. All French clock candidates assigned the brother to “His.”
The French protection warning retained “makeshift”, but two generations added
a cardboard box and the third used the ambiguous “protective carton.” None
clearly established cardboard as the support. Count the ambiguous result as
unresolved. No materially correct baseline was damaged by selection. One full
seed-42 panel took 39.1 s of request time and three seeds took 115.9 s.

### Carrying emphasis across a cut

Two additional, entirely styled synthetic passages had 199 Spanish words in
italics and 202 French words in bold. Each was supplied as two manually
identified four-sentence groups. Hy translated the plain groups and the harness
wrapped the joined English once in the original style. Both assembled paragraphs
covered the full passage in the intended style. Both preserved the archive
opening time, three notebooks, two copies, the family, return of the key and
order of actions. Spanish left the author's gender implicit. French introduced
“elementary” for “petite école” and “duty caretaker” is imprecise for the guard.
This measures recovery feasibility on a deliberately narrow shape. It does
not establish that ordinary whole-paragraph generation would refuse these
controls. The [standalone replay](../scripts/experiments/replay_outer_emphasis.py)
accepts the [frozen groups](../src-tauri/tests/fixtures/translation/seed-trial/outer-emphasis.json).
A bad second draft returns the complete original in the replay tests. Links,
attributed styles, partial spans and mixed siblings are outside this prototype.

### Q4 versus Q8

| Seed 42 on seven passages | Q4_K_M | Q8_0 |
| --- | ---: | ---: |
| Clear meaning passes | 4/7 | 4/7 |
| Completed with matching marker signatures | 7/7 | 7/7 |
| Total request time, excluding model load | 39.1 s | 57.4 s |
| Highest sampled Intel GPU resident GTT allocation | 6.58 GiB | 10.37 GiB |
| GGUF size (decimal) | 5.15 GB | 8.73 GB |

Q8 ran on the same Intel Vulkan device and produced the same material request/order
and pronoun errors. Its “protective carton” improved on the invented “cardboard
box” but remained ambiguous. The [captured candidates](../src-tauri/tests/fixtures/translation/seed-trial/observed.json)
include the selected seeds and request timings. For the sampled GPU allocations
we read the server's Xe DRM fdinfo during inference, using a separate matching
seed-42 replay for Q4. All seven replay outputs matched the original Q4 baseline byte for byte. On this integrated GPU those allocations use shared
system memory. The measurement excludes other applications and unobserved peaks.
The timing comparison is a single serial panel per precision; Q4 ran during the
Q8 download. Interpret the timings as approximate. Q8 file SHA-256 was
`f116ef733c802630375183ba5f6c8f92506f2d354ed708f5b2b9efb7cf621849`
from [Tencent's pinned release](https://huggingface.co/tencent/Hy-MT3-7B-GGUF/tree/4447cb3fa166b0a9b7219fe942a7fa979ac46423).

Keep Q4 single-draft generation in desktop. Three seeds did not repair either
consequential error and Q8 used more memory and time. Keep whole-span recovery
experimental until a real refusal qualifies. The next release decision should
use independently published, longer documents with reference English and score
who acted, what they required, and which person a pronoun refers to across
paragraphs. Keep separate counts for omissions, silent meaning changes and
incorrect style or link scope.
