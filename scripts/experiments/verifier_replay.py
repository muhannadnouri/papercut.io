"""Score the frozen paragraph drafts with one local verifier per process."""
import argparse
import csv
import hashlib
import json
from pathlib import Path
import resource
import sys
import time


def inputs(bench, sample):
    """Replay the same frozen drafts and grades for each judge so generation variance cannot affect the comparison."""
    grades = {r["id"]: r["meaning"] for r in csv.DictReader(
        (bench / "comparison/scores.csv").read_text().splitlines(keepends=True))
        if r["arm"] == "plain" and r["model"] == "hy"}
    for filename, cohort in [("critic.json", "newer"), ("critic-published.json", "earlier")]:
        for row in json.loads((bench / "verifier" / filename).read_text()):
            yield row["id"], cohort, grades[row["id"]], row["source"], row["draft"]
    reader_errors = {"es-1", "es-4", "fr-23", "fr-137"}
    for row in map(json.loads, sample.read_text().splitlines()):
        key = f"{row['language']}-{row['paragraph']}"
        yield key, "reader", "error" if key in reader_errors else "ok", row["source"], row["draft"]


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("engine", choices=["transquest", "transquest-bf16", "metricx", "qwen"])
    parser.add_argument("benchmark", type=Path, help="experiments/hy-mt3 checkout at cddad29d")
    parser.add_argument("weights", type=Path)
    parser.add_argument("--server", type=Path)
    args = parser.parse_args()
    sample = Path(__file__).resolve().parents[2] / "docs/paragraph-quantity-sample.jsonl"
    rows = list(inputs(args.benchmark, sample))
    assert len(rows) == len({r[0] for r in rows}) == 68
    sys.path.insert(0, str((args.benchmark / "verifier").resolve()))

    def run(score):
        for key, cohort, grade, source, draft in rows:
            start = time.perf_counter()
            result = score(source, draft)
            print(json.dumps(dict(id=key, cohort=cohort, grade=grade,
                                  seconds=time.perf_counter() - start, **result)), flush=True)

    if args.engine == "qwen":
        from critic import server, chat, CRITIQUE, QWEN_SHA, digest
        assert args.server and digest(args.weights) == QWEN_SHA
        with server(args.server, args.weights, "qwen-verifier-replay") as sock:
            def criticize(source, draft):
                prompt = CRITIQUE + "\n\n" + json.dumps(dict(source=source, draft=draft), ensure_ascii=False)
                response, _ = chat(sock, prompt, True)
                review = json.loads(response)
                assert review["verdict"] in {"REVIEW", "PASS"}
                return review
            run(criticize)
    else:
        import torch
        torch.set_num_threads(6)
        if args.engine.startswith("transquest"):
            from transformers import XLMRobertaTokenizer, XLMRobertaForSequenceClassification
            for name, pin in {
                "pytorch_model.bin": "03e2bc90c3849b5468045a4bf13a09d41daf270c572eda2427854071b894f9dc",
                "config.json": "7c8c51fbdd5973c8701ed0cd2284fa770ffb8453624924caac8f59a2e2ca9968",
                "sentencepiece.bpe.model": "cfc8146abe2a0488e9e2a0c56de7952f7c11ab059eca145a0a727afce0db2865",
            }.items():
                with (args.weights / name).open("rb") as f:
                    assert hashlib.file_digest(f, "sha256").hexdigest() == pin
            tokenizer = XLMRobertaTokenizer.from_pretrained(args.weights, local_files_only=True)
            model, info = XLMRobertaForSequenceClassification.from_pretrained(
                args.weights, local_files_only=True, output_loading_info=True, low_cpu_mem_usage=True,
                torch_dtype=torch.bfloat16 if args.engine == "transquest-bf16" else torch.float32)
            assert not info["missing_keys"] and not info["mismatched_keys"]
            def score(source, draft):
                batch = tokenizer(source, draft, return_tensors="pt", truncation=False)
                length = batch.input_ids.shape[1]
                if length > 512:
                    return dict(score=None, tokens=length)
                return dict(score=model(**batch).logits.item(), tokens=length)
        else:
            from metricx import PINS, T5TokenizerFast
            for name, pin in PINS.items():
                with (args.weights / name).open("rb") as f:
                    assert hashlib.file_digest(f, "sha256").hexdigest() == pin
            sys.path.insert(0, str(args.weights.resolve()))
            from models import MT5ForRegression
            tokenizer = T5TokenizerFast(vocab_file=str(args.weights / "spiece.model"), legacy=True, extra_ids=0)
            model = MT5ForRegression.from_pretrained(args.weights, torch_dtype="auto",
                                                     low_cpu_mem_usage=True, local_files_only=True)
            def score(source, draft):
                ids = tokenizer(f"source: {source} candidate: {draft}", return_tensors="pt").input_ids
                assert ids.shape[1] <= 1536 and ids[0, -1] == tokenizer.eos_token_id
                ids = ids[:, :-1]
                return dict(score=model(input_ids=ids, attention_mask=torch.ones_like(ids)).predictions.item(),
                            tokens=ids.shape[1])
        model.eval()
        print("parameters", sum(p.numel() for p in model.parameters()), file=sys.stderr)
        with torch.inference_mode():
            run(score)
    for name, who in [("client", resource.RUSAGE_SELF), ("child", resource.RUSAGE_CHILDREN)]:
        print(name, "peak KiB", resource.getrusage(who).ru_maxrss, file=sys.stderr)


if __name__ == "__main__":
    main()
