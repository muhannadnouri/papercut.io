from datetime import datetime, timezone
import tomllib
import unittest

from scripts.checks.check_zbus_waiver import ROOT, check_lock, check_release

BEFORE = datetime(2027, 1, 9, 23, 59, 59, tzinfo=timezone.utc)


class ZbusWaiver(unittest.TestCase):
    def setUp(self):
        with (ROOT / "src-tauri/Cargo.lock").open("rb") as lock:
            self.packages = tomllib.load(lock)["package"]
        self.by_name = {p["name"]: p for p in self.packages}

    def test_expiry_boundary(self):
        check_lock(self.packages, BEFORE)
        with self.assertRaisesRegex(ValueError, "expired"):
            check_lock(self.packages, datetime(2027, 1, 10, tzinfo=timezone.utc))

    def test_identity_changes(self):
        for name in ("zbus", "tauri-plugin-opener", "tauri-plugin-single-instance"):
            for key in ("version", "source", "checksum"):
                with self.subTest(name=name, key=key), self.assertRaises(ValueError):
                    check_lock([dict(p, **{key: "changed"}) if p["name"] == name else p
                                for p in self.packages], BEFORE)

    def test_second_copy_and_new_consumer(self):
        with self.assertRaises(ValueError):
            check_lock(self.packages + [dict(self.by_name["zbus"], version="6.9.0")], BEFORE)
        with self.assertRaisesRegex(ValueError, "consumers"):
            check_lock(self.packages + [{"name": "other", "dependencies": ["zbus 5.17.0"]}], BEFORE)

    def test_removed_consumer(self):
        self.by_name["tauri-plugin-opener"]["dependencies"].remove("zbus")
        with self.assertRaisesRegex(ValueError, "consumers"):
            check_lock(self.packages, BEFORE)

    def test_release_review_is_tag_specific(self):
        note = "<!-- RUSTSEC-2026-0724 v1.2.3 Linux risk accepted by @test-maintainer -->"
        check_release("v1.2.3", note)
        for invalid in ("", note.replace("v1.2.3", "v1.2.2"), note.replace("@test-maintainer", "")):
            with self.assertRaises(ValueError):
                check_release("v1.2.3", invalid)


if __name__ == "__main__":
    unittest.main()
