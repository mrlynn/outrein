# Job kits

A job kit is a set of 12 real jobs for one kind of user, with checks that decide pass or fail. Kits answer the question a person has before choosing a model: will it do my work?

| Kit | Id | Jobs such as |
| --- | --- | --- |
| Engineering | `engineering` | Fix a bug from a report, write tests, answer a question about code |
| Writing and communication | `writing` | Cut an email to 80 words, explain an outage to customers, apply a style guide |
| Knowledge work | `knowledge` | List the actions from a meeting, reconcile two lists, say when the answer isn't there |
| Science and data | `science` | Clean a sensor log, find the flaw in a study, compare absolute and relative risk |
| Video work | `video` | Cut a script to 60 seconds, shift subtitles, write chapters |

The Video kit is about helping people who make videos. Outrein doesn't take video as input. One of its jobs shows the model a still frame, and is left out for models that can't see images.

## Running them

```sh
outrein kits list                                   # kits and jobs
outrein kits show knowledge meeting-actions         # one job as a model sees it
outrein kits run -m ollama::qwen4:latest -k writing # one kit, three tries per job
outrein kits run -m qwen4:latest,qwen3.5:9b --out ~/kits
```

`-m auto` lets [Auto](auto.md) pick the model for each job, as it would for a new chat, so Auto can be compared with always using one model. Each try in `results.json` names the model it picked, and its time includes the choice.

Models run one after another, so only one is in memory at a time. `results.json` and `results.md` are saved after every try. Running the same command again carries on where it stopped; `--fresh` starts over. Tries from another version of Outrein, another version of a kit, another build of the model or another Mac are not mixed in.

Each try gets its own temporary folder and a chat that is deleted afterwards. Memory, skills, subagents, web search, image generation, git and MCP servers are off, and tools set to Ask are allowed, as in the [bench](bench.md). Other settings are yours. For results to compare with someone else's, use a fresh `--data-dir`.

Engineering runs tasks from `bench/tasks`, so it needs Node.js, and Python 3 for one job. On macOS its checks run in the same sandbox as the agent's shell commands, because they run code the model wrote.

Ctrl-C stops at once. The try it was on is dropped and the rest is kept.

## From the window

The model list in the assistant sheet runs the same tests. **Test** is one try at each job, **Test more** brings it to three, and one model is tested at a time. Outrein starts `outrein kits run` as a process of its own, so the test never touches your chats, their MCP servers or their approvals, and it ends if Outrein quits. While it runs, a second copy of the built-in engine may be loaded beside your chat's, so a big model can slow both.

Results are in `kits/` in the app's data folder, one folder for each model and kit. Any folder there with a `results.json` from this Mac is read, so you can copy a terminal run in. Results from an older Outrein or an older kit are still shown, marked as such, and left out of the comparison.

## In the Model hub

A model's page in the Model hub shows how it does on each kit, before anyone downloads it. The scores come from full runs we did, kept in `src/discover/kitScores.json`, with the Mac, the version and the date beside them. A model on this Mac has **Test it here** on each kit, and its own result then takes the place of ours.

To add a model, do a full run with a clean data folder and hand the results to the script:

```sh
outrein --data-dir /tmp/clean kits run -m ollama::gemma4:12b --bench bench --out /tmp/run
node scripts/kit-scores.mjs /tmp/run/results.json
```

Then add the model's other names, such as its Hugging Face repo, to `names`. Check first that they are the same weights: a finetune or an uncensored copy is another model, and never gets a score it didn't earn.

## Reading the results

- **Passed every try** and **passed sometimes** are separate, because local models vary from run to run.
- Two models are "about the same, or too close to call" unless a sign test over the jobs says the gap is unlikely to be luck. With 12 jobs, that takes a lead of at least 6 jobs to 0.
- When a model passes a quarter or less of a kit's first round, the other rounds are skipped.
- A try that ran out of time or steps, or got stuck, counts as not passed and says so.

No model judges another. Whether writing has a good voice is for a person to say, so the kits don't score it.

## Writing a job

Kits are TOML files in `src-tauri/kits/`. They hold text and rules, never code. A job has a `prompt`, optional `files`, and `checks`:

| Check | Holds when |
| --- | --- |
| `words` | The word count is between `min` and `max` |
| `contains` | `all` phrases, one of `any`, and `none` of these appear |
| `matches` | A pattern is found between `min` and `max` times |
| `number` | A number is within `tolerance`, on a line that matches `near` |
| `known_numbers` | Every number comes from the prompt, the files or `allow`. "two" in the source allows 2 |
| `json`, `csv` | The data is the same; list and row order count only when `ordered` |
| `srt` | A valid subtitle file with these times and line limits |
| `stamps` | Chapter times in order, with one inside each of `hits` |
| `unchanged` | These files are exactly as they were |

A check looks at the reply, or at `file`. Thinking, curly quotes, long dashes and Markdown emphasis never change a verdict.

Every job also has:

- `variants`: three sets of names and numbers for `{{name}}` slots. Each try uses the next one.
- `good` and `good_files`: a result that passes.
- `bad`: likely mistakes, made by swapping text in the good result, and the check that has to catch each one.

`outrein kits check` proves all of this without a model: doing nothing fails, the good result passes in every variant, and each mistake is caught by the check it names. The Rust tests run the same proof. Raise the kit's `version` when a job, a variant or a check changes.
