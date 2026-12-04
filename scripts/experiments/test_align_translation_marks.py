import unittest

from align_translation_marks import project


class ProjectionTests(unittest.TestCase):
    def test_reordered_nested_markers_keep_exact_english_range(self):
        source = '<p><em data-pc="0"><strong data-pc="1">Tres</strong></em> cajas.</p>'
        result = project(source, "Boxes: three.", lambda *_: {(0, 2), (1, 0), (2, 3)})
        self.assertEqual(result["draft"], '<p>Boxes: <em data-pc="0"><strong data-pc="1">three</strong></em>.</p>')

    def test_incomplete_shared_and_discontinuous_ranges_abstain(self):
        source = '<p><em data-pc="0">seulement trois</em> cartes.</p>'
        for links in [{(0, 0)}, {(0, 0), (1, 1), (2, 1)}, {(0, 0), (1, 2)}]:
            with self.subTest(links=links):
                self.assertIsNone(project(source, "only three cards.", lambda *_: links)["draft"])


if __name__ == "__main__":
    unittest.main()
