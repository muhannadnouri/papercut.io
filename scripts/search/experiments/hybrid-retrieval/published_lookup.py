"""Evaluate literal identifier ranking on a disposable library of published files."""
import json
import sqlite3
import sys
from hashlib import sha256
from pathlib import Path

from replay import identifier_pattern, literal_identifier_rank, load, verified_lexical

PROTOCOL = Path(__file__).with_name("published-lookup.json")


def documents(db, protocol):
    rows = list(db.execute("SELECT id, url, original_file_name, format, text_status, sections FROM uploaded_documents"))
    found = {name: (identifier, url, fmt, status, count) for identifier, url, name, fmt, status, count in rows}
    assert len(found) == len(rows) and found.keys() == protocol["sources"].keys()
    for name, (identifier, _, fmt, status, count) in found.items():
        assert identifier == protocol["sources"][name]["sha256"], name
        assert fmt == Path(name).suffix[1:] and count > 0 and status != "processing", name
    return found


def prepare(db, protocol):
    docs = documents(db, protocol)
    requests = []
    for case in protocol["queries"]:
        request = {"id": case["id"], "query": case["query"], "mode": "all"}
        if case.get("scope"):
            request["documentUrls"] = [docs[name][1] for name in case["scope"]]
        requests.append(request)
    return requests


def score(db, protocol, native):
    docs = documents(db, protocol)
    sections = {identifier: {} for identifier, *_ in docs.values()}
    for identifier, ordinal, page, text, encoded in db.execute(
        "SELECT document_id, ordinal, page_index, text, body_ranges FROM uploaded_sections"
    ):
        ranges = [[r["start"], r["end"]] for r in json.loads(encoded)] if encoded is not None else [
            [0, len(text.encode())]
        ] if text else []
        sections[identifier][ordinal] = {"sectionIndex": ordinal, "pageIndex": page, "text": text, "bodyRanges": ranges}
    outcomes = []
    names = {data[0]: name for name, data in docs.items()}
    for case, row in zip(protocol["queries"], native["queries"], strict=True):
        assert case["id"] == row["id"] and case["query"] == row["query"]
        request = row["request"]
        assert request["mode"] == "all"
        pattern = identifier_pattern(request["query"], request["exactPhrases"])
        hits = row["response"]["results"]
        for hit in hits:
            source = sections[hit["documentId"]][hit["sectionIndex"]]
            assert source["pageIndex"] == hit["pageIndex"], case["id"]
        ranked = literal_identifier_rank(hits, sections, pattern) if pattern else hits
        baseline = [names[hit["documentId"]] for hit in hits]
        trial = [names[hit["documentId"]] for hit in ranked]
        assert len(baseline) == len(set(baseline)) and set(baseline) == set(trial)
        if case.get("scope"):
            assert set(trial).issubset(case["scope"])

        target = case["target"]
        target_hit = next((hit for hit in hits if names[hit["documentId"]] == target), None)
        target_span = verified_lexical(target_hit, sections) if target_hit else None
        target_source = sections[docs[target][0]] if target else {}
        literal_sections = [section["sectionIndex"] for section in target_source.values()
                            if pattern and pattern.search(section["text"])]
        outcomes.append({
            "id": case["id"],
            "query": case["query"],
            "target": target,
            "baseline": baseline,
            "preferLiteral": trial,
            "applicable": bool(pattern),
            "targetExtractedLiteralSections": literal_sections,
            "targetExcerpt": target_hit["excerpt"] if target_hit else None,
            "targetPage": target_hit["pageIndex"] if target_hit else None,
            "targetSection": target_hit["sectionIndex"] if target_hit else None,
            "targetVerifiedSpan": target_span,
            "acceptedLiteralResults": [names[hit["documentId"]] for hit in hits
                if pattern and (span := verified_lexical(hit, sections)) and pattern.search(span["text"])],
            "totalMs": row["measurements"]["total_ms"],
        })
    return {"documents": docs, "queries": outcomes}


if __name__ == "__main__":
    command, database, output, *extra = sys.argv[1:]
    protocol = load(PROTOCOL)
    with sqlite3.connect(Path(database).resolve().as_uri() + "?mode=ro", uri=True) as db:
        db.execute("PRAGMA query_only=ON")
        if command == "prepare" and not extra:
            result = prepare(db, protocol)
        elif command == "score" and len(extra) == 1:
            native = load(extra[0])
            assert native["queriesSha256"] == sha256(
                (json.dumps(prepare(db, protocol), ensure_ascii=False, indent=2) + "\n").encode()
            ).hexdigest()
            result = score(db, protocol, native)
        else:
            raise SystemExit("usage: published_lookup.py prepare DB REQUESTS | score DB RESULT NATIVE_REPORT")
    with Path(output).open("x") as file:
        json.dump(result, file, ensure_ascii=False, indent=2)
        file.write("\n")
