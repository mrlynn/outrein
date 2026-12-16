"""Parse short durations such as "1h30m", "45s" or "2h5s" into seconds."""

import re

UNITS = {"h": 3600, "m": 60, "s": 1}
PART = re.compile(r"(\d+)([hms])")


def parse(text):
    text = text.strip().lower()
    if not text:
        raise ValueError("empty duration")
    total = 0
    pos = 0
    for match in PART.finditer(text):
        if match.start() != pos:
            raise ValueError(f"bad duration: {text!r}")
        number, unit = match.groups()
        total += int(number[0]) * UNITS[unit]
        pos = match.end()
    if pos != len(text):
        raise ValueError(f"bad duration: {text!r}")
    return total
