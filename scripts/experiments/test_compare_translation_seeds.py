import unittest

from compare_translation_seeds import select_consensus


class Consensus(unittest.TestCase):
    def test_eligible_consensus_and_baseline_tie(self):
        rows = [{'valid': valid, 'output': output} for valid, output in
                [(False, 'B'), (True, 'A'), (True, 'B'), (True, 'B')]]
        select_consensus(rows)
        self.assertEqual([i for i, row in enumerate(rows) if row.get('pick')], [2])
        tie = [{'valid': True, 'output': text} for text in ('A', 'B')]
        select_consensus(tie)
        self.assertTrue(tie[0]['pick'])

    def test_abstains_without_a_completed_candidate(self):
        rows = [{'valid': False, 'output': 'incomplete'}]
        select_consensus(rows)
        self.assertNotIn('pick', rows[0])
