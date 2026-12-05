"""Compare context policies on one chapter of UTF-8 text, one paragraph per line."""
import argparse
import json
import re
import urllib.request
from html import escape

from benchmark_translation_chat import INSTRUCTION, complete

# Restrict the trigger to the opening clause: later pronouns often refer to
# someone already named in the target. These cues are intentionally incomplete.
CUES = {
    'es': r'(?:(?:y|pero)\s+)?(?:su|sus|él|ella|ellos|ellas|le|les|[a-záéíóúñ]+[óí])\b',
    'fr': r'(?:(?:et|mais)\s+)?(?:son|sa|ses|il|elle|ils|elles|lui|on\s+lui)\b',
}
LIMIT = 8192 - 1024


def wants_context(language, text):
    return bool(re.match(CUES[language], text.strip(), re.I))


def count_prompt(port, prompt):
    """Count the GGUF chat envelope as well as its message before allocating a generation."""
    def post(route, payload):
        request = urllib.request.Request(f'http://127.0.0.1:{port}/{route}', json.dumps(payload).encode(),
                                         {'Content-Type': 'application/json'})
        with urllib.request.urlopen(request, timeout=60) as response:
            return json.load(response)
    rendered = post('apply-template', {'messages': [{'role': 'user', 'content': prompt}]})['prompt']
    return len(post('tokenize', {'content': rendered, 'add_special': False, 'parse_special': True})['tokens'])


def select_arm(wanted, plain_tokens, context_tokens):
    """Reserve the reply budget for either arm. A target that cannot fit on its own needs splitting."""
    if plain_tokens > LIMIT:
        return 'needs_grouping'
    return 'context' if wanted and context_tokens is not None and context_tokens <= LIMIT else 'plain'


if __name__ == '__main__':
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('language', choices=CUES)
    parser.add_argument('source', type=argparse.FileType('r', encoding='utf-8'))
    parser.add_argument('--port', type=int, required=True)
    args = parser.parse_args()
    previous = ''
    for number, line in enumerate(args.source, 1):
        source = line.strip()
        if not source:
            continue
        plain = INSTRUCTION + '<p>' + escape(source) + '</p>'
        prompts = {'plain': plain}
        if previous:
            prompts['context'] = ('The preceding paragraph is context only. Use it to resolve references. '
                                  'Do not translate it or include it in your output.\n' + previous + '\n' + plain)
        counts = {arm: count_prompt(args.port, prompt) for arm, prompt in prompts.items()}
        selected = select_arm(wants_context(args.language, source), counts['plain'], counts.get('context'))
        for arm, prompt in prompts.items():
            if counts[arm] <= LIMIT and selected != 'needs_grouping':
                result = complete(args.port, prompt, 1024, sampler=dict(seed=42, temperature=.7, top_k=20,
                                  top_p=.6, repeat_penalty=1.05, cache_prompt=False, chat_template_kwargs={}))
            else:
                result = {'finish': 'skipped'}
            print(json.dumps(dict(number=number, arm=arm, selected=selected, prompt_tokens=counts[arm], **result)), flush=True)
        previous = source
