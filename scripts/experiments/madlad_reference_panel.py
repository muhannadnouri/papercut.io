"""Translate the native reference harness's JSON (language, plain text) pairs on CPU."""

import json
import sys
from pathlib import Path

import ctranslate2
import sentencepiece


def main():
    checkpoint = Path(sys.argv[1])
    tokenizer = sentencepiece.SentencePieceProcessor(model_file=str(checkpoint / "spiece.model"))
    translator = ctranslate2.Translator(str(checkpoint), device="cpu", compute_type="int8",
                                        inter_threads=1, intra_threads=4)
    for _, text in json.load(sys.stdin):
        tokens = tokenizer.encode("<2en> " + text, out_type=str) + ["</s>"]
        if len(tokens) >= 512:
            raise ValueError("Reference passage exceeds the trial input budget")
        result = translator.translate_batch([tokens], beam_size=1, max_decoding_length=512)[0]
        print("draft=" + json.dumps(tokenizer.decode(result.hypotheses[0])), flush=True)


if __name__ == "__main__":
    main()
