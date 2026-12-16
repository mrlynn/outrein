import unittest

from durations import parse


class Hidden(unittest.TestCase):
    def test_reported(self):
        self.assertEqual(parse("2h5s"), 7205)
        self.assertEqual(parse("90m"), 5400)

    def test_more(self):
        self.assertEqual(parse("1h30m"), 5400)
        self.assertEqual(parse(" 45S "), 45)
        self.assertEqual(parse("10h10m10s"), 36610)

    def test_still_rejects(self):
        for bad in ["", "h", "5x", "1h junk", "m5"]:
            with self.assertRaises(ValueError, msg=bad):
                parse(bad)


if __name__ == "__main__":
    unittest.main()
