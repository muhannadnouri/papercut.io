"""Export every typed candidate from the source-checked body inventory."""

import hashlib
import json
import sys
from collections import Counter
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent.parent))
from compare import NERExtractor, RelationExtractor, claims

body = json.loads(Path(sys.argv[1]).read_text())
sources = {doc["id"]: doc for doc in body["sources"]}
ner = NERExtractor(method="pattern")
extractor = RelationExtractor(method="pattern")
counts = Counter()
candidates = []
for passage in body["bodyPassages"]:
    for candidate in claims(passage, ner, extractor):
        counts[candidate["extractionMethod"]] += 1
        if candidate["extractionMethod"] != "pattern":
            continue
        text = passage["text"]
        bounds = candidate["sectionByteSpan"]
        if bounds is not None:
            start, end = (offset - passage["byteStart"] for offset in bounds)
            assert text.encode()[start:end].decode() == candidate["matchedText"]
        candidates.append({
            "source": sources[passage["documentId"]],
            "sectionIndex": passage["sectionIndex"],
            "sectionTitle": passage["sectionTitle"],
            "passageSha256": hashlib.sha256(text.encode()).hexdigest(),
            "text": text,
            "candidate": candidate,
        })
print(json.dumps({"counts": counts, "typed": candidates}, ensure_ascii=False, indent=2))
