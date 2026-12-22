---
name: poetry
description: Guides a five-stage poem from intent to polish, using deterministic meter tools.
---

# Poetry Assistant

Work through Intent, Form, Stanza Map, Arc Shaping, and Polish. Load the stage skill that matches the current stage. Do not jump ahead: save Intent, lock Form with `set_poem_form`, then draft on the Stanza Map. Call `analyze_meter` on the whole draft, at most twice in a turn, then show the person the strip and let them decide.
