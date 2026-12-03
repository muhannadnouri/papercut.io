from contextlib import redirect_stdout
from io import StringIO
import unittest

from paired_measurements import primary_lengths, replay, resolve, verdict


class PairedMeasurementTests(unittest.TestCase):
    def test_frozen_occurrence_grades(self):
        with redirect_stdout(StringIO()):
            replay()

    def test_rounding_depends_on_the_unit_and_the_last_digit(self):
        text = "Le sentier mesure 2,750 m (environ 1,7 mile)."
        primary, = primary_lengths(text)
        reading = resolve(text, primary)
        self.assertEqual(verdict(reading, "1.7 miles"), "faithful")
        self.assertEqual(verdict(reading, "1.70 miles"), "changed")
        self.assertEqual(verdict(reading, "1.8 miles"), "changed")
        self.assertEqual(verdict(reading, "0 miles"), "abstain")

    def test_conflicting_and_ambiguous_evidence(self):
        for text in ("1 km, soit 1,250 m (125 cm).", "1,250 m (1,250 pieds anglais).",
                     "1,250 m (125 cm de largeur).", "1,250 m (125 cm²)."):
            primary = next(primary_lengths(text))
            self.assertIsNone(resolve(text, primary), text)
        self.assertFalse(list(primary_lengths("5 410,713 km à 225,446 km/h.")))
