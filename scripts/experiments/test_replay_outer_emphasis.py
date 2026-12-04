import unittest

from replay_outer_emphasis import recover


class OuterEmphasis(unittest.TestCase):
    def test_reassembles_all_or_keeps_original(self):
        for mark in ('em', 'strong'):
            src = f'<p><{mark}>Una. Otra.</{mark}></p>'
            groups = ['Una.', 'Otra.']
            for second in ('', '<p></p>', '<p><a>bad</a></p>', 'broken'):
                outputs = iter(['<p>One.</p>', second])
                self.assertEqual(recover(src, groups, lambda _: next(outputs)), src)
            outputs = iter(['<p>One.</p>', '<p>Another.</p>'])
            self.assertEqual(recover(src, groups, lambda _: next(outputs)),
                             f'<p><{mark}>One. Another.</{mark}></p>')

    def test_skips_partial_spans_attributes_and_nested_links(self):
        for src in ('<p>Inicio. <em>Otra.</em></p>', '<p><em id="n">Una. Otra.</em></p>',
                    '<p><em>Una. <a>Otra.</a></em></p>', '<p><em>Una.</em> Otra.</p>'):
            self.assertEqual(recover(src, ['Una.', 'Otra.'], lambda _: self.fail()), src)
