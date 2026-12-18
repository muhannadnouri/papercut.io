"""Capture input tensors and expected inference from the pinned Python fallback."""

import argparse
import json
import os
from pathlib import Path

from run import loaded_helpers, verify_models, write_json


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--models", type=Path, required=True)
    parser.add_argument("--stage3", type=Path, required=True)
    parser.add_argument("--out", type=Path, required=True)
    args = parser.parse_args()
    snapshot = verify_models(args.models)
    for key in list(os.environ):
        if key.startswith("MYNA_"):
            del os.environ[key]
    os.environ.update(MYNA_NO_NATIVE="1", OPENBLAS_NUM_THREADS="1", OMP_NUM_THREADS="1")

    import cv2
    import numpy as np
    from hashlib import file_digest
    from myna_ocr.crop import resize, strip_ink
    from myna_ocr.detect import DET_LONG, Detector, decode, page_to_input
    from myna_ocr.ortsess import session
    from myna_ocr.recognize import WIDTH_MULTIPLE

    cv2.setNumThreads(1)
    manifest = json.loads((args.stage3 / "browser-rasters.json").read_text())
    args.out.mkdir(parents=True)
    result = {"model": snapshot, "detector": [], "readers": []}
    detector = Detector(str(args.models / "det.onnx"), threads=1)
    crops32, crops48 = [], []
    for name in ("english-operations-scan", "arabic-mixed", "hybrid-cargo"):
        row = next(row for row in manifest["pages"] if row["id"] == name and row["index"] == 0)
        path = args.stage3 / row["raster"]
        with path.open("rb") as stream:
            if file_digest(stream, "sha256").hexdigest() != row["raster_sha256"]:
                raise ValueError(f"raster changed: {name}")
        gray = cv2.imread(str(path), cv2.IMREAD_GRAYSCALE)
        ink, _ = page_to_input(gray, DET_LONG)
        prediction = detector.sess.run(["out"], {"x": ink[None, None]})[0]
        ink.astype("<f4").tofile(args.out / f"{name}.input.f32")
        prediction.astype("<f4").tofile(args.out / f"{name}.output.f32")
        height, width = ink.shape
        lines = [
            {"centre": centre.tolist(), "height": float(line_height), "score": float(score)}
            for centre, line_height, score in decode(prediction[0])
        ]
        line = max(detector(gray), key=lambda line: line.box[2] - line.box[0])
        strip, _ = strip_ink(gray, line.centre, line.H)
        gray.tofile(args.out / f"{name}.gray.u8")
        strip.astype("<f4").tofile(args.out / f"{name}.strip.f32")
        result["detector"].append({
            "name": name, "height": height, "width": width, "lines": lines,
            "source_width": gray.shape[1], "source_height": gray.shape[0], "strip_width": strip.shape[1],
            "strip_line": {"centre": line.centre.tolist(), "height": float(line.H), "score": float(line.score)},
        })
        crops32.append(resize(strip, 32))
        crops48.append(resize(strip, 48))
    for graph in sorted(args.models.glob("rec_topk*.onnx")):
        reader = session(str(graph), threads=1)
        height = reader.get_inputs()[0].shape[2]
        crops = crops32 if height == 32 else crops48
        widths = [crop.shape[1] for crop in crops]
        width = ((max(widths) + WIDTH_MULTIPLE - 1) // WIDTH_MULTIPLE) * WIDTH_MULTIPLE
        ink = np.zeros((len(crops), 1, height, width), np.float32)
        for i, crop in enumerate(crops):
            ink[i, 0, :, :widths[i]] = crop
        feed = {"x": ink, "widths": np.array(widths, np.int64)}
        styles = []
        if any(node.name == "style" for node in reader.get_inputs()):
            styles = [0.0, 1.0, 0.5]
            feed["style"] = np.array(styles, np.float32)
        ids, conf, lengths = reader.run(["ids", "conf", "lengths"], feed)
        frame_width = width / ids.shape[1]
        expected = []
        for classes, scores, length in zip(ids, conf, lengths):
            classes, scores = classes[:length], scores[:length]
            keep = classes != 0
            keep[1:] &= classes[1:] != classes[:-1]
            expected.append([
                {"class_id": int(classes[t]), "confidence": float(scores[t]), "x": (int(t) + 0.5) * frame_width}
                for t in np.flatnonzero(keep)
            ])
        np.concatenate([crop.ravel() for crop in crops]).astype("<f4").tofile(args.out / f"{graph.name}.input.f32")
        result["readers"].append({
            "graph": graph.name, "height": height, "widths": widths, "styles": styles, "expected": expected,
        })
    if len(result["readers"]) != 8 or loaded_helpers():
        raise ValueError("expected eight fallback readers and no optional C helpers")
    write_json(args.out / "reference.json", result)


if __name__ == "__main__":
    main()
