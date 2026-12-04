"""Research-only replay for a paragraph entirely inside one plain em or strong element."""
import argparse
import json
import xml.etree.ElementTree as ET

from benchmark_translation_chat import complete, INSTRUCTION


def recover(source, groups, translate):
    """Use caller-reviewed sentence boundaries. An ineligible source or late refusal keeps the original."""
    p = ET.fromstring(source)
    if p.tag != 'p' or p.attrib or p.text or len(p) != 1:
        return source
    mark = p[0]
    if mark.tag not in ('em', 'strong') or mark.attrib or len(mark) or mark.tail:
        return source
    if not all(groups) or ' '.join(groups) != mark.text:
        return source
    staged = []
    for group in groups:
        node = ET.Element('p')
        node.text = group
        draft = translate(ET.tostring(node, encoding='unicode'))
        try:
            result = ET.fromstring(draft)
        except ET.ParseError:
            return source
        if result.tag != 'p' or result.attrib or len(result) or not (result.text or '').strip():
            return source
        staged.append(result.text)
    mark.text = ' '.join(staged)
    return ET.tostring(p, encoding='unicode')


if __name__ == '__main__':
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--port', required=True, type=int)
    parser.add_argument('fixture')
    args = parser.parse_args()

    def translate(paragraph):
        sampler = dict(temperature=.7, seed=42, top_k=20, top_p=.6, repeat_penalty=1.05, cache_prompt=False)
        r = complete(args.port, INSTRUCTION + paragraph, 1024, sampler=sampler)
        return r['output'] if r['finish'] == 'stop' else ''

    with open(args.fixture) as fixture:
        for row in json.load(fixture):
            print(recover(row['source'], row['groups'], translate))
