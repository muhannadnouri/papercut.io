"""Measure extraction and indexed endpoint lookup on replay outputs."""

import json
import resource
import sys
import time
from collections import defaultdict
from pathlib import Path

from compare import NERExtractor, RelationExtractor, claims, endpoints, terms


def measure(selection):
    ner = NERExtractor(method="pattern")
    extractor = RelationExtractor(method="pattern")
    postings = defaultdict(set)
    passages_by_document = defaultdict(list)
    concept_keys = set()
    relation_counts = defaultdict(int)

    def add(identifier, passage):
        relations = claims(passage, ner, extractor)
        concept_keys.update(terms(passage["text"]))
        for relation in relations:
            relation_counts[relation["extractionMethod"]] += 1
        keys = endpoints(relations)
        passages_by_document[identifier].append(keys)
        for key in keys:
            postings[key].add(identifier)

    start = time.perf_counter()
    cpu = time.process_time()
    for identifier, passage in selection:
        add(identifier, passage)
    build = time.perf_counter() - start
    build_cpu = time.process_time() - cpu

    lookups = [keys for document in passages_by_document.values() for keys in document if keys]

    def lookup(keys):
        return set().union(*(postings.get(key, ()) for key in keys))

    start = time.perf_counter()
    first_count = len(lookup(lookups[0])) if lookups else 0
    first = time.perf_counter() - start
    start = time.perf_counter()
    for _ in range(100):
        for keys in lookups:
            lookup(keys)
    warm = (time.perf_counter() - start) / (100 * len(lookups)) if lookups else None

    artifact_bytes = len(json.dumps({key: sorted(ids) for key, ids in postings.items()}, ensure_ascii=False).encode())
    typed_candidates = relation_counts["pattern"]
    first_id = selection[0][0]
    sample = [passage for identifier, passage in selection if identifier == first_id]
    start = time.perf_counter()
    for passage in sample:
        add(f"incremental:{first_id}", passage)
    increment = time.perf_counter() - start
    return {
        "documents": len(passages_by_document) - 1,
        "passages": len(selection),
        "whitespaceTokens": sum(len(p["text"].split()) for _, p in selection),
        "termConcepts": len(concept_keys),
        "rawTypedCandidates": typed_candidates,
        "typedEndpointKeys": len(postings),
        "postingsJsonBytes": artifact_bytes,
        "graphBuildMs": round(build * 1000, 2),
        "graphBuildCpuMs": round(build_cpu * 1000, 2),
        "firstLookupUs": round(first * 1e6, 2) if lookups else None,
        "firstLookupDocuments": first_count,
        "meanWarmLookupUs": round(warm * 1e6, 2) if warm is not None else None,
        "incrementalDocumentPassages": len(sample),
        "incrementalDocumentMs": round(increment * 1000, 2),
        "peakRssKiB": resource.getrusage(resource.RUSAGE_SELF).ru_maxrss,
    }


def collect(native):
    if "bodyPassages" in native:
        return [(passage["documentId"], passage) for passage in native["bodyPassages"]]
    passages = {}
    for query in native["queries"]:
        response = query["response"]
        excluded = set(response.get("passageMapExcluded", []))
        if "passageNeighborhoods" not in response:
            continue
        for i, passage in enumerate(response["results"]):
            if i not in excluded:
                key = tuple(passage[key] for key in ("documentId", "sectionIndex", "byteStart", "byteEnd"))
                passages[key] = passage
    return [(key[0], passage) for key, passage in sorted(passages.items())]


if __name__ == "__main__":
    native, workload = sys.argv[1:]
    base = collect(json.loads(Path(native).read_text()))
    assert base
    if workload.isdigit():
        replicas = int(workload)
        documents = {identifier for identifier, _ in base}
        assert replicas % len(documents) == 0
        selection = [(f"{i}:{identifier}", passage)
                     for i in range(replicas // len(documents)) for identifier, passage in base]
    else:
        assert workload == "original"
        selection = base
    print(json.dumps(measure(selection)))
