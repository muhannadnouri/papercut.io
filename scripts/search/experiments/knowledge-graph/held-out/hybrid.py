"""Offline A/B/H replay on the same fixed passages and inspection policy."""

import json
import sys
from collections import Counter
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent.parent))
from compare import inspect_steps, terms, walk


def hybrid_rows(results, baseline, eligible):
    texts = [passage["text"].strip() for passage in results]
    phrases = [
        {pair for pair in terms(text) if all(len(word) >= 3 for word in pair)}
        for text in texts
    ]
    frequency = Counter(pair for index in eligible for pair in phrases[index])
    rare = {pair for pair, count in frequency.items() if 2 <= count <= 5}
    shared = [pairs & rare for pairs in phrases]
    rows = []
    for index, row in enumerate(baseline):
        scores = [(len(shared[index] & shared[other]), other) for other in eligible
                  if index in eligible and other != index and other not in row
                  and texts[index] != texts[other]]
        count, candidate = min(scores, key=lambda pair: (-pair[0], pair[1]), default=(0, None))
        # Keep the nearest existing link first and reserve one early slot for the experiment.
        rows.append((row[:1] + [candidate] + row[1:])[:5] if count >= 2 else row.copy())
    return rows


def replay(native, base_score, judgments):
    previous = {task["id"]: task for task in base_score["tasks"]}
    tasks = []
    for query in native["queries"]:
        key = query["id"]
        earlier = previous[key]
        response = query["response"]
        results = response["results"]
        original = response.get("passageNeighborhoods")
        excluded = set(response.get("passageMapExcluded", []))
        eligible = set(range(len(results))) - excluded if original is not None else set()
        baseline = original if original is not None else [[] for _ in results]
        hybrid = hybrid_rows(results, baseline, eligible)
        assert all(len(row) <= 5 and len(row) == len(set(row)) and set(row) <= eligible
                   and index not in row and (index in eligible or not row)
                   and len(set(row) - set(baseline[index])) <= 1
                   for index, row in enumerate(hybrid))
        paths = {arm: path for arm, path in earlier["paths"].items() if arm in ("A", "B")}
        hops = {}
        if "B" in paths:
            start = earlier["startRank"] - 1
            labels = judgments[key].get("labels", {})
            assert paths["B"] == inspect_steps(walk(baseline, start), results, labels)
            assert paths["A"] == inspect_steps(((start, i) for i in range(len(results)) if i != start),
                                               results, labels)
            paths["H"] = inspect_steps(walk(hybrid, start), results, labels)
            hops = {arm: [i + 1 for i in rows[start]] for arm, rows in (("B", baseline), ("H", hybrid))}
        tasks.append({
            "id": key, "paths": paths, "control": earlier["control"],
            "startRank": earlier["startRank"], "unavailable": earlier["unavailable"],
            "eligibleCenters": len(eligible), "firstHop": hops,
            "edges": {"B": sum(map(len, baseline)), "H": sum(map(len, hybrid))},
            "added": sum(len(set(new) - set(old)) for old, new in zip(baseline, hybrid)),
            "dropped": sum(len(set(old) - set(new)) for old, new in zip(baseline, hybrid)),
        })
    return {"tasks": tasks}


if __name__ == "__main__":
    sample = [{"text": t} for t in ("water pressure changes upstream", "other words here",
                                     "water pressure changes downstream", "water pressure changes upstream")]
    checked = hybrid_rows(sample, [[1], [], [], []], {0, 1, 2, 3})
    assert checked[0] == [1, 2] and checked[3] == [2]
    assert hybrid_rows(sample, [[1], [], [], []], {0, 1, 3}) == [[1], [], [], []]
    native, base, grades, out = map(Path, sys.argv[1:])
    data = replay(*(json.loads(p.read_text()) for p in (native, base, grades)))
    with out.open("x") as handle:
        json.dump(data, handle, ensure_ascii=False, indent=2)
