"""Additional context, multilingual, and abstract-concept spot checks."""

import json

from compare import NERExtractor, RelationExtractor, claims, terms

# Source texts in these two probes are public domain in the USA.
# https://www.gutenberg.org/cache/epub/3300/pg3300-images.html
# https://www.gutenberg.org/files/2000/2000-h/2000-h.htm
PROBES = {
    "smith-english": "It is the circulating capital which furnishes the materials and wages of labour, and puts industry into motion.",
    "cervantes-spanish": "La libertad, Sancho, es uno de los más preciosos dones que a los hombres dieron los cielos",
    "arabic-attribution": "ترى الكاتبة أن تقسيم العمل قد يرفع الإنتاجية ولا يؤدي دائمًا إلى الاغتراب.",
    "spanish-employment": "Nora Benton trabaja para Harbor Research Lab.",
    "english-employment": "Nora Benton works for Harbor Research Lab.",
    "accented-spanish": "María López trabaja para Harbor Research Lab.",
    "capital-economics": "An increase in capital investment can finance new equipment.",
    "capital-city": "An increase in capital investment changed housing near the capital city.",
    "database-isolation": "Transaction isolation can reduce contention in a database.",
    "social-isolation": "Social isolation can reduce participation in community life.",
    "ambiguous-isolation": "Isolation can reduce opportunities for contact in both contexts.",
}

if __name__ == "__main__":
    ner = NERExtractor(method="pattern")
    extractor = RelationExtractor(method="pattern")
    observations = {}
    for key, text in PROBES.items():
        observations[key] = {
            "text": text,
            "mentions": [(entity.text, entity.label) for entity in ner.extract(text)],
            "relations": claims({"text": text, "byteStart": 0}, ner, extractor),
        }
    assert observations["english-employment"]["relations"][0]["matchedText"] == PROBES["english-employment"][:-1]
    pairs = [("capital-economics", "capital-city"), ("database-isolation", "social-isolation"),
             ("database-isolation", "ambiguous-isolation"), ("english-employment", "spanish-employment")]
    associations = {f"{left}/{right}": sorted(terms(PROBES[left]) & terms(PROBES[right]))
                    for left, right in pairs}
    print(json.dumps({"probes": observations, "sharedTerms": associations}, ensure_ascii=False, indent=2))
