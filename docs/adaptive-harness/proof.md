# Before and after

How to tell whether the [adaptive harness](prd.md) helps a model on this Mac. The comparison is fair: the same tasks, the same seed for each pair, and two arms.

- **Baseline** turns the adaptive harness off. Tuning does not move dials. The guard only stops the same call with the same result, as it did before the PRD. Self-check, handoff, and learned suggestions stay off. The person's own tool mode and temperature stay as they are.
- **Adaptive** uses today's defaults.

Held-out bench tasks stay unnamed. A gap that sits inside Lab's noise is always called **no clear difference**.

## Run it

Put the app binary on your PATH, or use the copy inside the app. See [the headless runner](../headless.md).

A first quick run, one or more installed models:

```sh
outrein prove --suite quick --repeats 3 --out ~/outrein-prove-quick
```

On a laptop this is several minutes to tens of minutes per model. The quick suite uses a short probe set and the smoke bench tasks.

A fuller run:

```sh
outrein prove --suite full --repeats 3 --out ~/outrein-prove-full
```

This can take hours per model. It runs the rest of the probes and every visible bench task, plus held-out tasks when `OUTREIN_BENCH_HELD_OUT` is set.

Questions about Outrein itself use a different suite:

```sh
outrein prove --suite help --out ~/outrein-prove-help
```

That suite scores whether `outrein_help` returns the right guide sections, including the status section for questions about the live model, memory, connections and voice. It does not compare Baseline and Adaptive. See [Asking Outrein about itself](../help.md).

Name models when you want a specific set:

```sh
outrein prove --models ollama::qwen2.5:7b,ollama::llama3.1:8b --suite quick --repeats 3 --out ~/outrein-prove-quick
```

If you name none, Outrein uses installed chat models that fit in memory, at most four. A model that would spill out of memory is left out and named in the report.

The same folder can be continued after a stop. Pass `--fresh` to start over. Ctrl-C stops between trials and still writes the report for what finished.

In the app, open **Test › Lab › Before and after**. Pick models, start, watch progress, and stop if you need to. The window stays usable while the run goes. **Save as a card** keeps the verdict.

The pictures below are a labeled sample preview, not a real run.

![Before and after setup, light](../screenshots/prove/prove-setup-light.png)
![Before and after setup, dark](../screenshots/prove/prove-setup-dark.png)
![Before and after sample verdicts, light](../screenshots/prove/prove-score-light.png)
![Before and after sample verdicts, dark](../screenshots/prove/prove-score-dark.png)

## Read the report

`report.md` leads each model with one plain sentence:

- **Adaptive passed more tool-calling tasks; the difference is bigger than the noise**
- **No clear difference**
- **Adaptive did worse on …**

Each category then uses words and a short bar (`most`, `about half`, `some`, `few`, `none`). The numbers live in `evidence.json`.

One repeat cannot show a spread, so a single repeat is always **no clear difference**. Use three repeats when you want the noise rule to speak.

Baseline and Adaptive share a seed for each pair, when the server allows a seed. Adaptive may still use a tuned temperature; that is part of the harness under test. Baseline keeps the temperature you set.

## What is recorded

For each arm: pass rate per probe category, stuck or looping turns stopped, malformed tool-call repairs, time, tokens, and handoffs offered. The report also names the chip, memory, and OS, the way a card does.

The bench needs Node, the same as [the everyday-task bench](../bench.md).
