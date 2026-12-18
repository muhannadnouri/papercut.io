"""Assemble reviewed examples from Stage 3 artifacts and one limited conversion."""

import argparse
import json
from pathlib import Path
import subprocess
import sys

from build_copy import build


HERE = Path(__file__).resolve().parent


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--corpus", type=Path, required=True)
    parser.add_argument("--stage3", type=Path, required=True)
    parser.add_argument("--models", type=Path, required=True)
    parser.add_argument("--out", type=Path, required=True)
    args = parser.parse_args()
    args.out.mkdir(parents=True, exist_ok=True)
    specs = json.loads((HERE / "examples.json").read_text(encoding="utf-8"))
    for name, review in specs.items():
        fixture = review["fixture"]
        pdf = args.corpus / "pdf" / f"{fixture}.pdf"
        conversion = args.stage3 / "myna-pdf" / fixture
        if "limit" in review:
            conversion = args.out / "partial-conversion"
            subprocess.run([
                sys.executable, str(HERE.parent / "run.py"), str(pdf),
                "--models", str(args.models), "--out", str(conversion), "--pages", str(review["limit"]),
            ], check=True, timeout=150)
        build(pdf, conversion, args.stage3 / "plain-html" / f"{fixture}.html", review, args.out / name)
        print(name, flush=True)


if __name__ == "__main__":
    main()
