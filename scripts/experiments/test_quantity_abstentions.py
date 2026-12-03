"""Check which frozen occurrence pairs each experimental rule withholds."""
import json
from pathlib import Path
import unittest

from evaluate_quantity_spans import compare, should_abstain, unmark


class QuantityAbstentionTests(unittest.TestCase):
    def test_replay_changes_and_archived_hits(self):
        docs = Path(__file__).resolve().parents[2] / "docs"
        for rule, changes in (
            ("historical-comma", {"fr-technical-s2-p103": False}),
            ("repeated-value", {"altitude-only": True, "reverse-and-repeat": False,
                                "repeated-height": True}),
        ):
            withheld = []
            archived_hits = []
            for filename in ("quantity-span-cases.jsonl", "quantity-span-holdout.jsonl"):
                for row in map(json.loads, (docs / filename).read_text().splitlines()):
                    source, left = unmark(row["source"])
                    draft, right = unmark(row["draft"])
                    gold = set(zip(left, right, strict=True))
                    for w in compare(source, draft, row["language"])["warnings"]:
                        exact = (tuple(w["source"]), tuple(w["draft"])) in gold
                        if should_abstain(rule, source, draft, row["language"], w):
                            withheld.append((row["id"], exact))
                        elif row["cohort"] == "archive" and exact:
                            archived_hits.append(row["id"])
            self.assertCountEqual(withheld, changes.items(), rule)
            self.assertCountEqual(archived_hits, ["marathon", "alfacar"], rule)

    def test_decimal_comma_can_hide_a_real_error(self):
        source = "La latte mesure 1,250 m, soit un mètre et quart."
        draft = "The slat measures 1,250 m, or one and a quarter meters."
        warning, = compare(source, draft, "fr")["warnings"]
        self.assertTrue(should_abstain("historical-comma", source, draft, "fr", warning))


if __name__ == "__main__":
    unittest.main()
