"""Prepare and score the offline replay using native app responses."""
import html
import json
import re
import statistics
import sys
import time
import unicodedata
from pathlib import Path

PROTOCOL = Path(__file__).with_name("protocol.json")


def load(path):
    return json.loads(Path(path).read_text())


def prepare(corpus, protocol):
    documents = list(corpus["documents"])
    for identifier, title, paragraphs in protocol["documents"]:
        rendered = "".join(f"<p>{html.escape(text)}</p>" for text in paragraphs)
        documents.append({
            "id": identifier, "domain": "diagnostic", "source": f"fixture:{identifier}",
            "html": f"<html><head><title>{html.escape(title)}</title></head><body>{rendered}</body></html>",
        })
    assert len({doc["id"] for doc in documents}) == len(documents)
    return {"documents": documents, "queries": protocol["queries"]}


def normalize(text):
    folded = unicodedata.normalize("NFKD", text.casefold())
    text = "".join(ch for ch in folded if not unicodedata.combining(ch))
    return " ".join(text.split())


def evidence_match(text, anchors):
    return bool(anchors) and all(re.search(normalize(anchor), normalize(text)) for anchor in anchors)


def verified_lexical(hit, source_sections):
    """Require a single unambiguous authored body span for reader navigation."""
    if hit["matchScope"] == "title" or "<mark>" not in hit["excerpt"]:
        return None
    text = html.unescape(re.sub(r"</?mark>", "", hit["excerpt"])).strip()
    text = text.removeprefix("…").removesuffix("…").strip()
    if not text:
        return None
    section = source_sections[hit["documentId"]][hit["sectionIndex"]]
    source = section["text"].encode()
    needle = text.encode()
    start = source.find(needle)
    if start < 0 or source.find(needle, start + 1) >= 0:
        return None
    end = start + len(needle)
    if not any(lo <= start and end <= hi for lo, hi in section["bodyRanges"]):
        return None
    if section.get("pageIndex") != hit["pageIndex"]:
        return None
    return {"text": text, "sectionIndex": section["sectionIndex"], "byteStart": start, "byteEnd": end}


def rrf(semantic, lexical):
    by_id = {hit["documentId"]: hit for hit in reversed(semantic + lexical)}
    dr = {hit["documentId"]: rank for rank, hit in enumerate(semantic, 1)}
    lr = {hit["documentId"]: rank for rank, hit in enumerate(lexical, 1)}
    return sorted(by_id.values(), key=lambda hit: (
        -sum(1 / (60 + ranks[hit["documentId"]]) for ranks in (dr, lr) if hit["documentId"] in ranks),
        dr.get(hit["documentId"], float("inf")), hit["documentId"],
    ))[:50]


def score(native, protocol):
    sections = {doc: {row["sectionIndex"]: row for row in rows} for doc, rows in native["sourceSections"].items()}
    output = []
    for case, row in zip(protocol["queries"], native["queries"], strict=True):
        assert case["id"] == row["id"]
        target, anchors = case["target"], case["anchors"]
        if target:
            assert evidence_match(" ".join(section["text"] for section in sections[target].values()), anchors), case["id"]
        semantic = row["response"]["results"]
        for hit in semantic:
            source = sections[hit["documentId"]][hit["sectionIndex"]]["text"].encode()
            assert source[hit["byteStart"]:hit["byteEnd"]].decode() == hit["text"]
        start = time.perf_counter_ns()
        lexical = {}
        for mode in ("all", "broader"):
            lexical[mode] = []
            for hit in row[mode]["response"]["results"]:
                exact = verified_lexical(hit, sections)
                lexical[mode].append({**hit, "text": exact["text"] if exact else "",
                                      "verified": exact})
        broader = {hit["documentId"]: hit["verified"] for hit in lexical["broader"] if hit["verified"]}
        combined = [{**hit, **broader.get(hit["documentId"], {})} for hit in semantic]
        variants = {**lexical, "conceptual": semantic, "same-document": combined,
                    "rrf-broader": rrf(semantic, lexical["broader"])}
        evaluator_ms = (time.perf_counter_ns() - start) / 1e6
        assert [hit["documentId"] for hit in semantic] == [hit["documentId"] for hit in combined]
        if case.get("document_ids") is not None:
            assert all(hit["documentId"] in case["document_ids"] for hits in variants.values() for hit in hits)
        results = {}
        for mode, hits in variants.items():
            result_ids = [hit["documentId"] for hit in hits]
            assert len(set(result_ids)) == len(result_ids)
            matches = [(rank, hit) for rank, hit in enumerate(hits, 1) if hit["documentId"] == target]
            rank, candidate = matches[0] if matches else (None, {})
            results[mode] = {
                "rank": rank, "fullEvidence": evidence_match(candidate.get("text", ""), anchors),
                "evidence": candidate.get("text", ""), "first": result_ids[0] if hits else None,
                "firstExcerpt": hits[0].get("text", "") if hits else "",
                "exactExcerptVerified": bool(candidate.get("verified")) if mode in lexical else None,
                "returned": len(hits),
            }
        output.append({"id": case["id"], "language": case["language"], "kind": case["kind"],
                       "target": target, "results": results,
                       "swappedExcerpts": sum(a["text"] != b["text"] for a, b in zip(semantic, combined)),
                       "ms": {"conceptual": row["conceptualMs"],
                              **{mode: row[mode]["measurements"]["total_ms"] for mode in lexical},
                              "offline assembly and RRF": evaluator_ms}})
    positives = [row for row in output if row["target"]]
    totals = {}
    for group in ("all", "fact", "exact", "en", "es", "ar", "mix"):
        subset = positives if group == "all" else [
            row for row in positives if group in (row["kind"], row["language"])
        ]
        totals[group] = {"queries": len(subset), "methods": {}}
        for mode in variants:
            hits = [row["results"][mode] for row in subset]
            totals[group]["methods"][mode] = {
                "first": sum(hit["rank"] == 1 for hit in hits),
                "top10": sum(bool(hit["rank"] and hit["rank"] <= 10) for hit in hits),
                "fullFirst": sum(hit["fullEvidence"] and hit["rank"] == 1 for hit in hits),
                "fullTop10": sum(hit["fullEvidence"] and hit["rank"] <= 10 for hit in hits),
            }
    return {"totals": totals, "queries": output,
            "medianMs": {key: statistics.median(row["ms"][key] for row in output) for key in output[0]["ms"]}}


def identifier_pattern(query, phrases):
    if not phrases and re.fullmatch(r"[A-Z]{2,6}-[0-9]{2,8}", query):
        return re.compile(rf"(?<![\w-]){re.escape(query)}(?![\w-])")
    return None


def literal_identifier_rank(hits, sections, pattern):
    def priority(hit):
        span = verified_lexical(hit, sections)
        return bool(span and pattern.search(span["text"]))

    return sorted(hits, key=priority, reverse=True)


def exact_diagnostics(native, requests):
    sections = {doc: {row["sectionIndex"]: row for row in rows} for doc, rows in native["sourceSections"].items()}
    results = []
    for (identifier, query, phrases, target), row in zip(requests, native["queries"], strict=True):
        assert identifier == row["id"]
        pattern = identifier_pattern(query, phrases)
        modes = {}
        for name, response in (("all", row["all"]["response"]),
                               ("broader", row["broader"]["response"]),
                               ("conceptual", row["response"])):
            hits = response["results"]
            ids = [hit["documentId"] for hit in hits]
            modes[name] = {"first": next(iter(ids), None), "rank": ids.index(target) + 1 if target in ids else None,
                           "returned": len(ids)}
            if name == "all" and pattern:
                ranked = [hit["documentId"] for hit in literal_identifier_rank(hits, sections, pattern)]
                assert set(ranked) == set(ids)
                modes["all, literal ID first"] = {"first": next(iter(ranked), None),
                    "rank": ranked.index(target) + 1 if target in ranked else None, "returned": len(ranked)}
        results.append({"id": identifier, "target": target, "modes": modes})
    return results


if __name__ == "__main__":
    command, source, destination = sys.argv[1:]
    protocol = load(PROTOCOL)
    if command in ("prepare-exact", "score-exact"):
        requests = load(PROTOCOL.with_name("exact-lookup.json"))
        if command == "prepare-exact":
            protocol = {**protocol, "queries": [
                {"id": identifier, "query": query, "exact_phrases": phrases}
                for identifier, query, phrases, _ in requests
            ]}
            result = prepare(load(source), protocol)
        else:
            result = exact_diagnostics(load(source), requests)
    else:
        result = {"prepare": prepare, "score": score}[command](load(source), protocol)
    with Path(destination).open("x") as stream:
        json.dump(result, stream, ensure_ascii=False, indent=2)
        stream.write("\n")
