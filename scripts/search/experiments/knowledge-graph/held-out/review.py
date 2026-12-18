"""Prepare method-hidden evidence for the frozen walkthrough."""

import json
import sys
from pathlib import Path

HERE = Path(__file__).parent


def packet(native, comparison):
    protocol = json.loads((HERE / "protocol.json").read_text())
    expected = {task["id"]: task for task in protocol["tasks"]}
    inspected = {}
    if comparison is not None:
        for task in comparison["tasks"]:
            inspected[task["id"]] = {
                step["document"] for path in task["paths"].values() for step in path
            }
    for entry in native["queries"]:
        task = expected[entry["id"]]
        if task.get("control"):
            continue
        print(f"\n## {task['id']}\n{entry['query']}\nSuccess: {task['useful']}")
        chosen = inspected.get(task["id"], set()) if comparison is not None else {task["start"]}
        for passage in sorted(entry["response"]["results"], key=lambda item: item["documentId"]):
            if passage["documentId"] in chosen:
                print(passage["documentId"], passage["text"], sep=" | ")


if __name__ == "__main__":
    native = json.loads(Path(sys.argv[1]).read_text())
    comparison = json.loads(Path(sys.argv[2]).read_text()) if len(sys.argv) > 2 else None
    packet(native, comparison)
