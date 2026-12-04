import unittest

from directive_phrase_repair import repair


class DirectiveRepairTests(unittest.TestCase):
    def test_only_visible_verb_changes(self):
        source = "Han pedido la evacuación."
        draft = '<p><em>They</em> have ordered the evacuation of <a data-pc="0">320 residents</a>.</p>'
        self.assertEqual(repair(source, draft), draft.replace("ordered", "requested"))

    def test_abstains_on_scope_or_markup_ambiguity(self):
        draft = "<p>They have ordered the evacuation.</p>"
        for source in ("No han pedido la evacuación.", "Según Ana, han pedido la evacuación.",
                       "Han pedido la evacuación, pero el juez ordenó esperar."):
            self.assertEqual(repair(source, draft), draft)
        for html in ('<p>They have ordered the evacuation',
                     '<p id="have ordered the evacuation">Wait.</p>',
                     '<p>They have <em>ordered</em> the evacuation.</p>',
                     '<p>They have ordered the evacuation and have ordered the evacuation.</p>'):
            self.assertEqual(repair("Han pedido la evacuación.", html), html)
