# Standalone Myna OCR experiment

Stage 1 measures the upstream CPU parser on a small PDF. See the
[feasibility report and Stage 1 results](../../docs/myna-ocr-feasibility.md#stage-1-results)
for the scope and review gate.

For Stage 2, use the [fixture corpus and build instructions](fixtures/README.md).
It pins the prepared inputs and ground truth for a later fallback-only evaluation.

For Stage 3, the [benchmark instructions](benchmark/README.md) reproduce
the [OCR and reconstruction results](../../docs/myna-ocr-benchmark.md).

Stages 4–6 cover [reading copies](reading-copy/README.md),
[translation](translation/README.md), and [the shared OCR adapter](../../docs/myna-ocr-adapter.md).
The [Stage 7 assessment](../../docs/myna-ocr-deployment.md) covers deployment
and which parts of this experiment to retain.

Use [native inference parity](../../docs/myna-ocr-native.md) to compare the
app's Rust code against the pinned Python fallback on the same raster tensors.

## Prepare the environment

Run from the repository root. The lock targets CPython 3.12 on Linux x86-64
with glibc 2.28 or later. Setup uses the network to fetch public artifacts. The
wheelhouse, model files and output are in the repository's ignored cache.

```sh
myna_dir="$PWD/experiments/myna-ocr"
myna_work="$PWD/.cache/myna-ocr/repro"
mkdir -p "$myna_work/wheels" "$myna_work/models"
uv venv --python 3.12 --seed "$myna_work/venv"
myna_python="$myna_work/venv/bin/python"
myna_lock="$myna_dir/requirements-linux-x86_64-py312.txt"

"$myna_python" -m pip download --only-binary=:all: --require-hashes \
  --dest "$myna_work/wheels" -r "$myna_lock"
unshare --user --map-root-user --net "$myna_python" -m pip install \
  --no-index --only-binary=:all: --find-links "$myna_work/wheels" \
  --require-hashes -r "$myna_lock"

myna_snapshot=$(sed -n '1s/^# .*@//p' "$myna_dir/models.sha256")
while read -r myna_hash myna_name; do
  curl --fail --silent --show-error --location --retry 2 \
    "https://huggingface.co/greasebird/myna-ocr/resolve/$myna_snapshot/$myna_name" \
    -o "$myna_work/models/$myna_name" || exit 1
done < <(tail -n +2 "$myna_dir/models.sha256")
(cd "$myna_work/models" && sha256sum -c "$myna_dir/models.sha256")
```

The wheel includes the C helper sources and their Linux build script. The
fallback run works without compiling them. To enable the comparison, build the
helpers in the same disposable environment with GCC and the pinned PDFium wheel.

```sh
myna_native=$("$myna_python" -c 'from pathlib import Path; import myna_ocr; print(Path(myna_ocr.__file__).parent / "native")')
PYTHON="$myna_python" bash "$myna_native/build.sh"
```

## Run offline and compare

Passing a new output directory prevents a retry from overwriting earlier results.
The smoke generator uses the Papercut column and scan fixtures, adds a mixed
page, then repeats the three pages for warm measurements. PDFium assigns a new
creation timestamp and trailer ID on save. Use the same generated PDF for both
arms.

```sh
"$myna_python" "$myna_dir/make_smoke_pdf.py" "$myna_work/smoke.pdf"
for myna_trial in 1 2 3; do
  if [ "$myna_trial" = 2 ]; then myna_order='native fallback'; else myna_order='fallback native'; fi
  for myna_mode in $myna_order; do
    myna_args=()
    if [ "$myna_mode" = native ]; then myna_args+=(--native); fi
    unshare --user --map-root-user --net "$myna_python" "$myna_dir/run.py" \
      "$myna_work/smoke.pdf" --models "$myna_work/models" \
      --out "$myna_work/$myna_mode-$myna_trial" --threads 1 "${myna_args[@]}" || exit 1
  done
  for myna_page in "$myna_work/fallback-$myna_trial"/page-*; do
    for myna_output in page.json page.html; do
      cmp "$myna_page/$myna_output" \
        "$myna_work/native-$myna_trial/${myna_page##*/}/$myna_output" || exit 1
    done
  done
done
```

To inspect the isolated network, run
`unshare --user --map-root-user --net cat /proc/net/dev /proc/net/route`.
Expect only loopback and no IPv4 routes. Linux must allow unprivileged user
and network namespaces for these commands. Run the experiment within an
equivalently disconnected environment if the host disables namespaces.

The worker writes raw JSON and HTML for each completed page, along with timings
and warnings. Page directories are one-based for browsing. JSON indices and the
manifest's inclusive unprocessed range are zero-based. Use each block's line
IDs for reading order. The manifest records source SHA-256 before and after the
run, elapsed time, child peak RSS, active helper library names and diagnostics.
For timing, use the first page's `elapsed_seconds` for startup through conversion,
page 2 for startup through the first scan, and `page_seconds` on pages 4–6 for
warm conversion. `worker_seconds` includes process startup, model loading,
serialization and writes. It excludes pre-run model hash verification.

The runner accepts a regular PDF up to 64 MiB. Use `--pages` to select the first
1–500 pages (default 12) and `--timeout` to set the worker deadline (default
120 seconds). Geometry is checked against 9 million pixels per page at the
upstream 200 DPI. The worker caps address space at 4 GiB and page artifacts at
64 MiB. A deliberately shortened conversion reports `limited` and its
unprocessed page range. Invalid or failed runs return `1`, timeout `124`, and
Ctrl-C or SIGTERM `130`. Completed pages survive an interruption. Empty text
pages carry a review note because the parser cannot confirm whether their source
is blank. View the raw HTML as an experiment artifact. Papercut import and export
validation belong to a later stage.

Run the bookkeeping tests with
`PYTHONDONTWRITEBYTECODE=1 python -m unittest discover -s experiments/myna-ocr -v`.
