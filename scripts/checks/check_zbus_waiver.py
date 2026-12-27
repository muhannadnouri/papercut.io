"""Fail closed before waiving RUSTSEC-2026-0724 or publishing Linux packages."""
import argparse
from datetime import datetime, timezone
from pathlib import Path
import re
import tomllib

ROOT = Path(__file__).resolve().parents[2]
EXPIRES = datetime(2027, 1, 10, tzinfo=timezone.utc)
# cargo audit scans the whole lockfile, including inactive targets. Check the
# same scope so a second zbus copy cannot inherit this advisory-wide exception.
REVIEWED = {
    "zbus": ("5.17.0", "a28b97f866896a4be7aefd2b5a8e01bb6773d19a775d54ab28b4d094b9a4480e"),
    "tauri-plugin-opener": ("2.5.3", "fc624469b06f59f5a29f874bbc61a2ed737c0f9c23ef09855a292c389c42e83f"),
    "tauri-plugin-single-instance": ("2.4.3", "b3214becf9ef5783c0ae99a3bb25adf5353a7a16ebf53e74b909e29205735c6c"),
}


def check_lock(packages, now):
    if now >= EXPIRES:
        raise ValueError("expired on 2027-01-10 UTC. Remove the waiver or review it again")
    for name, (version, checksum) in REVIEWED.items():
        matches = [p for p in packages if p["name"] == name]
        expected = (version, "registry+https://github.com/rust-lang/crates.io-index", checksum)
        identities = [(p["version"], p.get("source"), p.get("checksum")) for p in matches]
        if identities != [expected]:
            raise ValueError(f"expected exactly one reviewed crates.io copy of {name} {version}")

    # Cargo qualifies dependency names with version/source when ambiguous.
    parents = sorted(p["name"] for p in packages
                     if any(dep.split()[0] == "zbus" for dep in p.get("dependencies", [])))
    if parents != sorted(REVIEWED.keys() - {"zbus"}):
        raise ValueError(f"zbus consumers changed: {parents}")


def check_release(tag, notes):
    # The tag prevents an old sign-off copied into new release notes from counting.
    marker = rf"<!-- RUSTSEC-2026-0724 {re.escape(tag)} Linux risk accepted by @[a-zA-Z0-9][a-zA-Z0-9-]* -->"
    if not re.search(rf"^{marker}$", notes, re.MULTILINE):
        raise ValueError(f"missing Linux risk review for {tag}. See README.md before publishing")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--release", metavar="TAG")
    args = parser.parse_args()
    with (ROOT / "src-tauri/Cargo.lock").open("rb") as lock:
        check_lock(tomllib.load(lock)["package"], datetime.now(timezone.utc))
    if args.release is not None:
        if not re.fullmatch(r"v[0-9]+\.[0-9]+\.[0-9]+[a-zA-Z0-9.+-]*", args.release):
            raise ValueError("expected a version tag")
        notes = ROOT / "RELEASE_NOTES" / f"{args.release}.md"
        check_release(args.release, notes.read_text(encoding="utf-8"))
    print("::warning::RUSTSEC-2026-0724 remains open on Linux. Waiver expires 2027-01-10 00:00 UTC.")


if __name__ == "__main__":
    try:
        main()
    except (OSError, ValueError) as error:
        raise SystemExit(f"RUSTSEC-2026-0724: {error}") from error
