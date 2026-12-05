import unittest
from route_translation_context import LIMIT, select_arm, wants_context


class ContextRouting(unittest.TestCase):
    def test_preflight_uses_the_rendered_prompts_and_reserves_output(self):
        self.assertEqual(select_arm(True, LIMIT - 300, LIMIT), 'context')
        self.assertEqual(select_arm(True, LIMIT - 300, LIMIT + 1), 'plain')
        self.assertEqual(select_arm(True, LIMIT + 1, None), 'needs_grouping')
        self.assertEqual(select_arm(True, 150, None), 'plain')
        self.assertEqual(select_arm(False, 150, 200), 'plain')

    def test_only_source_opening_triggers(self):
        for language, text in [('es', 'Y firmó ayer.'), ('fr', 'Mais elle hésita.')]:
            self.assertTrue(wants_context(language, text))
        for language, text in [('es', 'El informe llegó ayer.'), ('fr', 'Marcel lui parla.')]:
            self.assertFalse(wants_context(language, text))
