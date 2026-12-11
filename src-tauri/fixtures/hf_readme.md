---
license: apache-2.0
base_model: Qwen/Qwen2.5-7B
---

# Qwen2.5-7B-Instruct

Qwen2.5-7B-Instruct is a 7.6B parameter instruction model.

## Benchmarks

Scores below are reported by the model authors on the model card. OpenHarness does not re-run them.

| Benchmark | Score |
| --- | --- |
| MMLU | 74.2 |
| HumanEval | 57.9 |
| GSM8K | 85.4 |

- GPQA: 36.4 (diamond)
- **IFEval**: 72.1

The chat template is ChatML. Tool calling is supported for the instruct checkpoint.
