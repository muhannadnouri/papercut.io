"""Compare ordinary translation and one source-only context paragraph on matched possessors."""
import argparse
import json
import xml.etree.ElementTree as ET
from benchmark_translation_chat import complete, INSTRUCTION


def cases():
    # Only the preceding paragraph identifies whose brother is meant.
    for language, people, previous, target in [
        ('fr', ('Jeanne', 'Pierre'), 'La pendule avançait de trois minutes. {} la remit à l’heure avant le retour de son frère.',
         '<p><em data-pc="0">Elle ne sonnait plus. Pourtant ses aiguilles tournaient encore.</em> Son frère garda le ressort cassé dans une boîte.</p>'),
        ('es', ('Elena', 'Pablo'), '{} reparó el reloj antes de que volviera su hermano.',
         '<p>Su hermano dejó el <strong data-pc="0">muelle roto</strong> en una caja.</p>'),
    ]:
        for person in people:
            yield language, person, previous.format(person), target


if __name__ == '__main__':
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--port', required=True, type=int)
    parser.add_argument('--chapter', nargs=2, action='append', default=[], metavar=('XHTML', 'VERSE'),
                        help='Also replay a plain verse with its actual preceding source verse.')
    parser.add_argument('--panel', type=argparse.FileType('r', encoding='utf-8'),
                        help='Use a frozen JSON case panel in place of the original matched controls.')
    args = parser.parse_args()
    panel = ([(r['language'], r['id'], r['previous'], r['target']) for r in json.load(args.panel)]
             if args.panel else list(cases()))
    for path, verse in args.chapter:
        doc = ET.parse(path)
        paragraphs = doc.findall('.//{*}p')
        index = int(verse) - 1
        if not 1 <= index < len(paragraphs) or len(paragraphs[index]):
            parser.error('Choose a plain verse with a preceding verse')
        target = ET.Element('p')
        target.text = paragraphs[index].text
        panel.append((doc.getroot().get('lang'), f'verse-{verse}',
                      ''.join(paragraphs[index - 1].itertext()), ET.tostring(target, encoding='unicode')))
    for language, person, previous, target in panel:
        for arm in ('plain', 'context'):
            prefix = '' if arm == 'plain' else (
                'The preceding paragraph is context only. Use it to resolve references. '
                'Do not translate it or include it in your output.\n' + previous + '\n')
            result = complete(args.port, prefix + INSTRUCTION + target, 1024,
                              sampler=dict(seed=42, temperature=.7, top_k=20, top_p=.6,
                                           repeat_penalty=1.05, cache_prompt=False, chat_template_kwargs={}))
            print(json.dumps(dict(language=language, person=person, arm=arm, **result)), flush=True)
