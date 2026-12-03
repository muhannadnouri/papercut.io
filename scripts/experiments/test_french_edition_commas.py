"""Regression checks for convention evidence and for the frozen conversion grades."""
from decimal import Decimal
import json
import unittest

from french_edition_commas import DOCS, convention, evidence
from evaluate_quantity_spans import unmark
from quantity_spans import mentions


class FrenchEditionCommasTests(unittest.TestCase):
    def test_exclude_target_and_require_unambiguous_independent_evidence(self):
        target = "Il y en a 1,200,000, puis 3,50."
        others = [("p1", target), ("p2", target), ("p3", "1,234 m. 1.1,25 et 1,23,45x.")]
        for sample, expected in [
            ("5,793 km.", "unresolved"),
            ("2,250,000 personnes.", "grouping"),
            ("2,25 km et 0,125 m.", "decimal"),
            ("2,250,000 personnes et 2,25 km.", "mixed"),
        ]:
            seen = evidence([*others, ("p4", sample)], {target})
            self.assertEqual(2, seen["paragraphs"])
            self.assertEqual(expected, convention(seen["counts"]))

    def test_target_values_and_graded_conversions(self):
        rows = list(map(json.loads, (DOCS / "quantity-comma-cases.jsonl").read_text().splitlines()))
        for row in rows:
            if row["cohort"] == "Hy":
                continue
            text, spans = unmark(row["draft"])
            source_metres = Decimal(row["source_metres"])
            if row["cohort"] == "valid-conversion":
                self.assertFalse(spans)
                self.assertTrue(any(source_metres in q.values for q in mentions(text, 0, len(text), "en")))
            else:
                (start, end), = spans
                q, = mentions(text, start, end, "en")
                value, = q.values
                self.assertIn(value / source_metres, {Decimal(1000), Decimal("0.001")})


if __name__ == "__main__":
    unittest.main()
