"""Run the frozen Hy seed panel on a local llama-server, outside desktop generation."""
import argparse
from difflib import SequenceMatcher
import json
from pathlib import Path
import xml.etree.ElementTree as ET

from benchmark_translation_chat import complete, INSTRUCTION

PANEL = Path(__file__).resolve().parents[2] / 'src-tauri/tests/fixtures/translation/seed-trial/seed-panel.json'


def structure(markup):
    try:
        return [(node.tag, node.attrib) for node in ET.fromstring(markup).iter()]
    except ET.ParseError:
        return None


def select_consensus(rows):
    """Keep seed order as the tie-breaker. Agreement is tested against independent meaning grades."""
    eligible = [row for row in rows if row['valid']]
    if eligible:
        def agreement(row):
            return sum(SequenceMatcher(None, row['output'], other['output'], autojunk=False).ratio()
                       for other in eligible)
        max(eligible, key=agreement)['pick'] = True


if __name__ == '__main__':
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--port', type=int, required=True)
    parser.add_argument('--seeds', nargs='+', type=int, default=[42, 17, 83])
    args = parser.parse_args()
    for case, source in json.loads(PANEL.read_text()).items():
        rows = []
        for seed in args.seeds:
            sampler = dict(seed=seed, temperature=.7, top_k=20, top_p=.6, repeat_penalty=1.05,
                           cache_prompt=False, chat_template_kwargs={})
            result = complete(args.port, INSTRUCTION + source, 1024, sampler=sampler)
            rows.append(dict(case=case, seed=seed, **result,
                             valid=result['finish'] == 'stop' and structure(result['output']) == structure(source)))
        select_consensus(rows)
        for row in rows:
            print(json.dumps(row, ensure_ascii=False), flush=True)
