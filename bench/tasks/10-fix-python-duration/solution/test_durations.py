import unittest

from durations import parse


class ParseTest(unittest.TestCase):
    def test_hours_and_minutes(self):
        self.assertEqual(parse("1h3m"), 3780)

    def test_seconds(self):
        self.assertEqual(parse("5s"), 5)

    def test_rejects_junk(self):
        with self.assertRaises(ValueError):
            parse("soon")

    def test_hours_and_seconds(self):
        self.assertEqual(parse("2h5s"), 7205)

    def test_two_digit_minutes(self):
        self.assertEqual(parse("90m"), 5400)


if __name__ == "__main__":
    unittest.main()
