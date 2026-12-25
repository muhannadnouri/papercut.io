"""Compare fixed-pool passage traversal and emit source-attributed candidates."""

import hashlib
import json
import re
import resource
import sys
import time
import unicodedata
from collections import defaultdict
from pathlib import Path

from semantica.semantic_extract import NERExtractor, RelationExtractor

BUDGET = 3
VERSION = "0.8.0"


def normalize(text):
    return "".join(c for c in unicodedata.normalize("NFKD", text.casefold()) if not unicodedata.combining(c))


def terms(text):
    words = re.findall(r"[^\W\d_]+", normalize(text), re.UNICODE)
    return set(zip(words, words[1:]))


def is_span(text, entity):
    return (
        0 <= entity.start_char < entity.end_char <= len(text)
        and text[entity.start_char:entity.end_char] == entity.text
    )


def claims(passage, ner, extractor):
    text = passage["text"]
    entities = ner.extract(text)
    candidates = []
    for relation in extractor.extract(text, entities):
        subject, obj = relation.subject, relation.object
        pattern = relation.metadata.get("pattern")
        matches = [
            match for match in re.finditer(pattern, text, re.IGNORECASE)
            if match.span("subject") == (subject.start_char, subject.end_char)
            and match.span("object") == (obj.start_char, obj.end_char)
        ] if pattern else []
        span = None
        if is_span(text, subject) and is_span(text, obj) and len(matches) == 1:
            match = matches[0]
            span = [passage["byteStart"] + len(text[:offset].encode()) for offset in match.span()]
        candidates.append({
            "subject": subject.text,
            "predicate": relation.predicate,
            "object": obj.text,
            "sectionByteSpan": span,
            "matchedText": matches[0][0] if span else None,
            "confidence": relation.confidence,
            "extractionMethod": relation.metadata.get("extraction_method"),
        })
    return candidates


def endpoints(relations):
    return {
        normalize(relation[key])
        for relation in relations if relation["sectionByteSpan"] is not None
        for key in ("subject", "object")
    }


def graph_rows(results, map_rows, eligible, relations):
    concepts = [terms(passage["text"]) for passage in results]
    inverted = defaultdict(set)
    for rank in eligible:
        for concept in concepts[rank]:
            inverted[concept].add(rank)
    entity_keys = [endpoints(row) for row in relations]

    with_shared, cooccurrence, typed = [], [], []
    for rank, row in enumerate(map_rows):
        with_shared.append(sorted(row, key=lambda other: -len(concepts[rank] & concepts[other])))
        if rank not in eligible:
            cooccurrence.append([])
            typed.append([])
            continue
        adjacent = set().union(*(inverted[key] for key in concepts[rank]))
        adjacent.discard(rank)
        # Terms in an adjacent passage co-occur there. They may lead to one more passage.
        bridge_terms = set().union(*(concepts[other] for other in adjacent))
        indirect = set().union(*(inverted[key] for key in bridge_terms)) - adjacent - {rank}
        text = results[rank]["text"].strip()
        different = lambda other: text != results[other]["text"].strip()
        direct = sorted(filter(different, adjacent), key=lambda other: (-len(concepts[rank] & concepts[other]), other))
        cooccurrence.append((direct + sorted(filter(different, indirect)))[:5])
        links = [other for other in eligible if other != rank and different(other)
                 and entity_keys[rank] & entity_keys[other]]
        typed.append(sorted(links, key=lambda other: (-len(entity_keys[rank] & entity_keys[other]), other))[:5])
    return {"B": map_rows, "C": with_shared, "D": cooccurrence, "E": typed}


def walk(rows, start):
    seen = {start}
    trail = [start]
    while trail:
        current = trail[-1]
        target = next((index for index in rows[current] if index not in seen), None)
        if target is None:
            trail.pop()
        else:
            seen.add(target)
            trail.append(target)
            yield current, target


def inspect_steps(steps, results, labels):
    inspected = []
    for center, target in steps:
        identifier = results[target]["documentId"]
        label = labels.get(identifier, "unreviewed")
        inspected.append({"fromRank": center + 1, "rank": target + 1, "document": identifier, "label": label})
        if label == "useful" or len(inspected) == BUDGET:
            break
    return inspected


def compare(native, judgments):
    ner = NERExtractor(method="pattern")
    extractor = RelationExtractor(method="pattern")
    sources = {source["id"]: source for source in native["sources"]}
    extraction_cache = {}
    tasks = []
    for query in native["queries"]:
        response = query["response"]
        results = response["results"]
        excluded = set(response.get("passageMapExcluded", []))
        map_available = "passageNeighborhoods" in response
        eligible = set(range(len(results))) - excluded if map_available else set()
        map_rows = response.get("passageNeighborhoods", [[] for _ in results])
        assert len(map_rows) == len(results) <= 50
        assert all(len(row) <= 5 and set(row) <= eligible and rank not in row
                   and (rank in eligible or not row) for rank, row in enumerate(map_rows))
        relation_rows = []
        for rank, passage in enumerate(results):
            text = passage["text"]
            assert passage["byteEnd"] - passage["byteStart"] == len(text.encode())
            key = (text, passage["byteStart"])
            if rank in eligible and key not in extraction_cache:
                extraction_cache[key] = claims(passage, ner, extractor)
            relation_rows.append(extraction_cache[key] if rank in eligible else [])

        rows = graph_rows(results, map_rows, eligible, relation_rows)
        judgment = judgments.get(query["id"], {})
        start_id = judgment.get("start")
        start = next((rank for rank, result in enumerate(results) if result["documentId"] == start_id), None)
        control = judgment.get("control", False)
        labels = judgment.get("labels", {})
        paths = {}
        if start is not None and start not in excluded and not control and not judgment.get("unavailable"):
            paths["A"] = inspect_steps(((start, i) for i in range(len(results)) if i != start), results, labels)
            if map_available:
                paths.update({arm: inspect_steps(walk(graph, start), results, labels) for arm, graph in rows.items()})
        evidence = []
        for rank, relations in enumerate(relation_rows):
            if not relations:
                continue
            passage = results[rank]
            evidence.append({
                "rank": rank + 1,
                "source": sources[passage["documentId"]],
                "sectionIndex": passage["sectionIndex"],
                "heading": passage["sectionTitle"],
                "passageByteSpan": [passage["byteStart"], passage["byteEnd"]],
                "passageSha256": hashlib.sha256(passage["text"].encode()).hexdigest(),
                "text": passage["text"],
                "extractor": f"Semantica {VERSION} pattern",
                "candidateRelations": relations,
            })
        tasks.append({
            "id": query["id"], "documents": len(results), "scannedPassages": response["scannedPassages"],
            "control": control, "startRank": start + 1 if start is not None else None,
            "unavailable": judgment.get("unavailable"),
            "presentationOrder": "AB" if len(tasks) % 2 == 0 else "BA",
            "mapAvailable": map_available, "eligibleCenters": len(eligible),
            "directedEdges": {arm: sum(map(len, graph)) for arm, graph in rows.items()},
            "firstHop": {arm: [i + 1 for i in graph[start]] for arm, graph in rows.items()} if start in eligible else {},
            "paths": paths, "evidence": evidence,
        })
    return {"tasks": tasks, "uniqueEligiblePassagesExtracted": len(extraction_cache)}


def main():
    report, grades, output = map(Path, sys.argv[1:])
    start = time.perf_counter()
    result = compare(json.loads(report.read_text()), json.loads(grades.read_text()))
    result["wallSeconds"] = round(time.perf_counter() - start, 3)
    result["peakRssKiB"] = resource.getrusage(resource.RUSAGE_SELF).ru_maxrss
    with output.open("x") as stream:
        json.dump(result, stream, ensure_ascii=False, indent=2)


if __name__ == "__main__":
    assert terms("Lectúra repetible") == {("lectura", "repetible")}
    assert list(walk([[1, 2], [0], []], 0)) == [(0, 1), (0, 2)]
    assert is_span("ص Nora Benton", type("EntitySpan", (), {
        "start_char": 2, "end_char": 13, "text": "Nora Benton"
    })())
    main()
