"""Exercise validation without regenerating the checked-in artwork."""
import importlib.util
import json
from pathlib import Path
import tempfile
import unittest
from unittest.mock import patch

from PIL import Image

spec = importlib.util.spec_from_file_location("feathers", Path(__file__).with_name("feathers.py"))
feathers = importlib.util.module_from_spec(spec)
spec.loader.exec_module(feathers)


class ValidationTests(unittest.TestCase):
    def validate(self, changed_pixels=False, corrupt_manifest=False, nondeterministic=False):
        with tempfile.TemporaryDirectory() as directory:
            stored = Path(directory)
            picture = Image.new("RGBA", (8, 8), (12, 34, 56, 255))
            picture.save(stored / "plate.png", compress_level=0)
            checksum = feathers.digest(stored / "plate.png")
            (stored / "manifest.json").write_text(json.dumps({"files": {
                "plate.png": "wrong" if corrupt_manifest else checksum,
            }}))
            calls = 0

            def render(destination):
                nonlocal calls
                calls += 1
                destination.mkdir(parents=True)
                generated = picture.copy()
                if changed_pixels or (nondeterministic and calls == 2):
                    generated.putpixel((0, 0), (0, 0, 0, 0))
                generated.save(destination / "plate.png", compress_level=9)
                return {"plate.png": feathers.digest(destination / "plate.png")}

            with patch.object(feathers, "OUT", stored), patch.object(feathers, "render_all", render), patch("sys.argv", ["feathers.py", "--check"]):
                feathers.main()

    def test_accepts_different_encoding_of_identical_pixels(self):
        self.validate()

    def test_rejects_changed_pixels(self):
        with self.assertRaisesRegex(SystemExit, "pixels differ"):
            self.validate(changed_pixels=True)

    def test_rejects_manifest_corruption(self):
        with self.assertRaisesRegex(SystemExit, "does not match manifest"):
            self.validate(corrupt_manifest=True)

    def test_rejects_nondeterministic_generation(self):
        with self.assertRaisesRegex(SystemExit, "not deterministic"):
            self.validate(nondeterministic=True)


if __name__ == "__main__":
    unittest.main()
