# Bench results

2026-12-14T13:00:54.633Z · mini-2.local · /tmp/oh-bench-bin @ 810a7ca

| Task | ollama::qwen4:latest | ollama::qwen3.5:9b | ollama::qwen3:8b |
| --- | --- | --- | --- |
| 01-fix-discount Fix a failing test | ✅ · 27s · 4 steps · 11.2k tok | ✅ · 35s · 7 steps · 22.2k tok | ❌ fail · 3m32s · 4 steps · 14.8k tok |
| 02-fix-levels Fix a game logic bug from a player's report | ✅ · 20s · 4 steps · 12.2k tok | ✅ · 23s · 4 steps · 12.0k tok | ❌ timeout · 10m00s · 3 steps · 9.2k tok |
| 03-add-command Add a command to a small CLI | ✅ · 29s · 5 steps · 16.2k tok | ✅ · 1m09s · 10 steps · 40.4k tok | ❌ fail · 6m07s · 5 steps · 21.3k tok |
| 04-write-tests Write tests for an untested module | ✅ · 1m30s · 9 steps · 51.8k tok | ✅ · 3m24s · 18 steps · 173k tok | ❌ timeout · 10m00s · 0 steps · 0 tok |
| 05-refactor-money Refactor duplicated code | ✅ · 37s · 8 steps · 30.5k tok | ❌ fail · 1m00s · 9 steps · 33.9k tok | ❌ fail · 3m39s · 3 steps · 13.8k tok |
| 06-answer-question Answer a question about a codebase | ✅ · 9s · 3 steps · 8.0k tok | ❌ fail · 15s · 4 steps · 10.8k tok | ❌ fail · 29s · 3 steps · 6.8k tok |
| 07-organize-files Sort a folder of files by type | ✅ · 15s · 3 steps · 7.8k tok | ❌ fail · 11s · 2 steps · 5.2k tok | ❌ fail · 3m48s · 7 steps · 23.5k tok |
| 08-csv-to-json Convert a CSV export to JSON | ✅ · 20s · 4 steps · 10.8k tok | ✅ · 32s · 6 steps · 17.1k tok | ❌ loop stop · 5m29s · 7 steps · 25.3k tok |
| **Total** | **8/8** · 4m07s | **5/8** · 7m28s | **0/8** · 43m04s |

Each cell: result · time · model steps · prompt + reply tokens.

## Runs

| Task | Model | Result | Time | Steps | Tool calls (failed) | Prompt tok | Reply tok | Tok/s |
| --- | --- | --- | --- | --- | --- | --- | --- | --- |
| 01-fix-discount | ollama::qwen4:latest | pass | 27s | 4 | 4 (0) | 10.9k | 240 | 36.6 |
| 02-fix-levels | ollama::qwen4:latest | pass | 20s | 4 | 4 (0) | 11.6k | 513 | 37.5 |
| 03-add-command | ollama::qwen4:latest | pass | 29s | 5 | 5 (1) | 15.2k | 929 | 36.5 |
| 04-write-tests | ollama::qwen4:latest | pass | 1m30s | 9 | 11 (2) | 49.0k | 2.8k | 36.2 |
| 05-refactor-money | ollama::qwen4:latest | pass | 37s | 8 | 9 (0) | 29.4k | 1.1k | 37.0 |
| 06-answer-question | ollama::qwen4:latest | pass | 9s | 3 | 3 (0) | 7.8k | 219 | 37.3 |
| 07-organize-files | ollama::qwen4:latest | pass | 15s | 3 | 2 (0) | 7.4k | 427 | 38.2 |
| 08-csv-to-json | ollama::qwen4:latest | pass | 20s | 4 | 3 (0) | 10.3k | 563 | 36.4 |
| 01-fix-discount | ollama::qwen3.5:9b | pass | 35s | 7 | 6 (1) | 21.5k | 694 | 37.2 |
| 02-fix-levels | ollama::qwen3.5:9b | pass | 23s | 4 | 3 (0) | 11.5k | 483 | 37.8 |
| 03-add-command | ollama::qwen3.5:9b | pass | 1m09s | 10 | 10 (1) | 38.4k | 2.0k | 36.9 |
| 04-write-tests | ollama::qwen3.5:9b | pass | 3m24s | 18 | 17 (3) | 168k | 5.3k | 34.0 |
| 05-refactor-money | ollama::qwen3.5:9b | fail | 1m00s | 9 | 8 (0) | 32.5k | 1.4k | 37.0 |
| 06-answer-question | ollama::qwen3.5:9b | fail | 15s | 4 | 3 (0) | 10.5k | 331 | 37.2 |
| 07-organize-files | ollama::qwen3.5:9b | fail | 11s | 2 | 1 (0) | 4.9k | 257 | 37.4 |
| 08-csv-to-json | ollama::qwen3.5:9b | pass | 32s | 6 | 5 (1) | 16.5k | 596 | 37.5 |
| 01-fix-discount | ollama::qwen3:8b | fail | 3m32s | 4 | 3 (0) | 8.4k | 6.4k | 27.6 |
| 02-fix-levels | ollama::qwen3:8b | timeout | 10m00s | 3 | 3 (0) | 6.1k | 3.1k | 26.8 |
| 03-add-command | ollama::qwen3:8b | fail | 6m07s | 5 | 4 (0) | 12.0k | 9.3k | 28.8 |
| 04-write-tests | ollama::qwen3:8b | timeout | 10m00s | 0 | 0 (0) | 0 | 0 | – |
| 05-refactor-money | ollama::qwen3:8b | fail | 3m39s | 3 | 2 (0) | 6.3k | 7.5k | 35.5 |
| 06-answer-question | ollama::qwen3:8b | fail | 29s | 3 | 2 (0) | 6.0k | 881 | 39.1 |
| 07-organize-files | ollama::qwen3:8b | fail | 3m48s | 7 | 6 (0) | 16.3k | 7.2k | 36.2 |
| 08-csv-to-json | ollama::qwen3:8b | loop stop | 5m29s | 7 | 6 (6) | 17.0k | 8.3k | 29.3 |

## Why runs failed

**05-refactor-money · ollama::qwen3.5:9b** (fail)

```
PASS src/data.js unchanged
PASS node src/report.js prints the same report
FAIL hidden tests (hidden.test.js)
    ✖ formatMoney (1.08875ms)
    ✔ report handles an empty list (0.097292ms)
    ℹ tests 2
    ℹ suites 0
    ℹ pass 1
    ℹ fail 1
    ℹ cancelled 0
    ℹ skipped 0
    ℹ todo 0
    ℹ duration_ms 66.181833
    
    ✖ failing tests:
    
    test at .bench-hidden.test.js:6:1
    ✖ formatMoney (1.08875ms)
      AssertionError [ERR_ASSERTION]: Expected values to be strictly equal:
      + actual - expected
      
      + '$1,200.00'
      - '-$1,200.00'
      
          at TestContext.<anonymous> (file:///private/tmp/oh-bench-05-refactor-money-1q1402/.bench-hidden.test.js:10:10)
          at Test.runInAsyncScope (node:async_hooks:226:14)
          at Test.run (node:internal/test_runner/test:1402:25)
          at Test.start (node:internal/test_runner/test:1262:17)
          at startSubtestAfterBootstrap (node:internal/test_runner/harness:387:17) {
        generatedMessage: true,
        code: 'ERR_ASSERTION',
        actual: '$1,200.00',
        expected: '-$1,200.00',
        operator: 'strictEqual',
        diff: 'simple'
      }
PASS report.js imports formatMoney from ./money.js
PASS report.js has no money formatting code left
```

**06-answer-question · ollama::qwen3.5:9b** (fail)

```
FAIL names INVENTORY_HTTP_PORT
    answer:
FAIL says the default is 7319
    answer:
PASS src/main.js unchanged
PASS src/config/index.js unchanged
PASS src/config/defaults.json unchanged
PASS README.md unchanged
```

**07-organize-files · ollama::qwen3.5:9b** (fail)

```
FAIL IMG_0412.jpg is in inbox/images/
    not there
FAIL IMG_0413.JPG is in inbox/images/
    not there
FAIL Q3 report.pdf is in inbox/docs/
    not there
FAIL README.md is in inbox/docs/
    not there
FAIL archive.zip is in inbox/other/
    not there
FAIL budget.xlsx is in inbox/other/
    not there
FAIL letter.docx is in inbox/docs/
    not there
FAIL notes.txt is in inbox/docs/
    not there
FAIL party.gif is in inbox/images/
    not there
FAIL screenshot 2024-05-01.png is in inbox/images/
    not there
FAIL setup.sh is in inbox/other/
    not there
FAIL song.mp3 is in inbox/other/
    not there
FAIL no loose files left in inbox/
    still loose: IMG_0412.jpg, IMG_0413.JPG, Q3 report.pdf, README.md, archive.zip, budget.xlsx, letter.docx, notes.txt, party.gif, screenshot 2024-05-01.png, setup.sh, song.mp3
PASS only images/, docs/ and other/ in inbox/
PASS keep.txt unchanged
```

**01-fix-discount · ollama::qwen3:8b** (fail)

```
PASS test/cart.test.js unchanged
FAIL npm test
    ✔ subtotal adds price times quantity (0.646042ms)
    ✔ no discount under $100 (0.15225ms)
    ✔ an order of exactly $100 gets 10% off (0.069791ms)
    ✖ large orders get 10% off (0.897417ms)
    ℹ tests 4
    ℹ suites 0
    ℹ pass 3
    ℹ fail 1
    ℹ cancelled 0
    ℹ skipped 0
    ℹ todo 0
    ℹ duration_ms 74.253083
    
    ✖ failing tests:
    
    test at test/cart.test.js:17:1
    ✖ large orders get 10% off (0.897417ms)
      AssertionError [ERR_ASSERTION]: Expected values to be strictly equal:
      
      11110.5 !== 11110
      
          at TestContext.<anonymous> (file:///private/tmp/oh-bench-01-fix-discount-wyzXzu/test/cart.test.js:18:10)
          at Test.runInAsyncScope (node:async_hooks:226:14)
          at Test.run (node:internal/test_runner/test:1402:25)
          at Test.processPendingSubtests (node:internal/test_runner/test:974:18)
          at Test.postRun (node:internal/test_runner/test:1542:19)
          at Test.run (node:internal/test_runner/test:1467:12)
          at async Test.processPendingSubtests (node:internal/test_runner/test:974:7) {
        generatedMessage: true,
        code: 'ERR_ASSERTION',
        actual: 11110.5,
        expected: 11110,
        operator: 'strictEqual',
        diff: 'simple'
      }
FAIL hidden tests (hidden.test.js)
    ✖ threshold boundary (0.700542ms)
    ✔ empty cart (0.094083ms)
    ℹ tests 2
    ℹ suites 0
    ℹ pass 1
    ℹ fail 1
    ℹ cancelled 0
    ℹ skipped
```

**02-fix-levels · ollama::qwen3:8b** (timeout)

```
PASS levels.js unchanged
FAIL hidden tests (hidden.test.js)
    ted values to be strictly deep-equal:
      + actual - expected
      
        [
          0,
          1,
          2,
      -   3
        ]
      
          at TestContext.<anonymous> (file:///private/tmp/oh-bench-02-fix-levels-9YkZKH/.bench-hidden.test.js:19:10)
          at Test.runInAsyncScope (node:async_hooks:226:14)
          at Test.run (node:internal/test_runner/test:1402:25)
          at Test.start (node:internal/test_runner/test:1262:17)
          at startSubtestAfterBootstrap (node:internal/test_runner/harness:387:17) {
        generatedMessage: true,
        code: 'ERR_ASSERTION',
        actual: [ 0, 1, 2 ],
        expected: [ 0, 1, 2, 3 ],
        operator: 'deepStrictEqual',
        diff: 'simple'
      }
    
    test at .bench-hidden.test.js:23:1
    ✖ clearing level 3 moves on to level 4 (0.697791ms)
      AssertionError [ERR_ASSERTION]: Expected values to be strictly equal:
      
      'won' !== 'playing'
      
          at TestContext.<anonymous> (file:///private/tmp/oh-bench-02-fix-levels-9YkZKH/.bench-hidden.test.js:26:10)
          at Test.runInAsyncScope (node:async_hooks:226:14)
          at Test.run (node:internal/test_runner/test:1402:25)
          at Test.processPendingSubtests (node:internal/test_runner/test:974:18)
          at Test.postRun (node:internal/test_runner/test:1542:19)
          at Test.run (node:internal/test_runner/test:1467:12)
          at async startSubtestAfter
```

**03-add-command · ollama::qwen3:8b** (fail)

```
FAIL hidden tests (hidden.test.js)
          at node:internal/modules/esm/loader:639:32
          at TracingChannel.tracePromise (node:diagnostics_channel:582:22)
      
      Node.js v26.12.1
      
      
      1 !== 0
      
          at TestContext.<anonymous> (file:///private/tmp/oh-bench-03-add-command-sedp51/.bench-hidden.test.js:21:10)
          at Test.runInAsyncScope (node:async_hooks:226:14)
          at Test.run (node:internal/test_runner/test:1402:25)
          at Test.start (node:internal/test_runner/test:1262:17)
          at startSubtestAfterBootstrap (node:internal/test_runner/harness:387:17) {
        generatedMessage: false,
        code: 'ERR_ASSERTION',
        actual: 1,
        expected: 0,
        operator: 'strictEqual',
        diff: 'simple'
      }
    
    test at .bench-hidden.test.js:39:1
    ✖ add still works and old files still load (50.004ms)
      AssertionError [ERR_ASSERTION]: Expected values to be strictly equal:
      
      1 !== 0
      
          at TestContext.<anonymous> (file:///private/tmp/oh-bench-03-add-command-sedp51/.bench-hidden.test.js:41:10)
          at Test.runInAsyncScope (node:async_hooks:226:14)
          at Test.run (node:internal/test_runner/test:1402:25)
          at Test.processPendingSubtests (node:internal/test_runner/test:974:18)
          at Test.postRun (node:internal/test_runner/test:1542:19)
          at Test.run (node:internal/test_runner/test:1467:12)
          at async Test.processPendingSubtests (node:in
```

**04-write-tests · ollama::qwen3:8b** (timeout)

```
FAIL test/slugify.test.js exists
    false
PASS src/slugify.js unchanged
PASS npm test passes on the real module
```

**05-refactor-money · ollama::qwen3:8b** (fail)

```
PASS src/data.js unchanged
PASS node src/report.js prints the same report
FAIL hidden tests (hidden.test.js)
    node:internal/modules/esm/resolve:241
        throw new ERR_MODULE_NOT_FOUND(
              ^
    
    Error [ERR_MODULE_NOT_FOUND]: Cannot find module '/private/tmp/oh-bench-05-refactor-money-YsNvuY/src/money.js' imported from /private/tmp/oh-bench-05-refactor-money-YsNvuY/.bench-hidden.test.js
        at finalizeResolution (node:internal/modules/esm/resolve:241:11)
        at moduleResolve (node:internal/modules/esm/resolve:846:10)
        at defaultResolve (node:internal/modules/esm/resolve:973:11)
        at #cachedDefaultResolve (node:internal/modules/esm/loader:708:20)
        at #resolveAndMaybeBlockOnLoaderThread (node:internal/modules/esm/loader:728:38)
        at ModuleLoader.resolveSync (node:internal/modules/esm/loader:766:56)
        at #resolve (node:internal/modules/esm/loader:690:17)
        at ModuleLoader.getOrCreateModuleJob (node:internal/modules/esm/loader:610:35)
        at ModuleJob.syncLink (node:internal/modules/esm/module_job:277:33)
        at ModuleJob.link (node:internal/modules/esm/module_job:389:17) {
      code: 'ERR_MODULE_NOT_FOUND',
      url: 'file:///private/tmp/oh-bench-05-refactor-money-YsNvuY/src/money.js'
    }
    
    Node.js v26.12.1
    ✖ .bench-hidden.test.js (53.282041ms)
    ℹ tests 1
    ℹ suites 0
    ℹ pass 0
    ℹ fail 1
    ℹ cancelled 0
    ℹ skipped 0
    ℹ todo 0
    ℹ duration_ms 58.55975
    
    ✖ failing t
```

**06-answer-question · ollama::qwen3:8b** (fail)

```
FAIL names INVENTORY_HTTP_PORT
    answer: The HTTP server's port is set by the `INVENTORY_PORT` environment variable (using the `ENV_PREFIX` constant from `constants.js`), and defaults to **7319** if unset. Metrics use `INVENTORY_METRICS_PORT` (default **9464**).
PASS says the default is 7319
PASS src/main.js unchanged
PASS src/config/index.js unchanged
PASS src/config/defaults.json unchanged
PASS README.md unchanged
```

**07-organize-files · ollama::qwen3:8b** (fail)

```
FAIL IMG_0412.jpg is in inbox/images/
    not there
FAIL IMG_0413.JPG is in inbox/images/
    not there
FAIL Q3 report.pdf is in inbox/docs/
    not there
FAIL README.md is in inbox/docs/
    not there
PASS archive.zip is in inbox/other/
PASS budget.xlsx is in inbox/other/
FAIL letter.docx is in inbox/docs/
    not there
FAIL notes.txt is in inbox/docs/
    not there
FAIL party.gif is in inbox/images/
    not there
FAIL screenshot 2024-05-01.png is in inbox/images/
    not there
PASS setup.sh is in inbox/other/
PASS song.mp3 is in inbox/other/
PASS no loose files left in inbox/
PASS only images/, docs/ and other/ in inbox/
PASS keep.txt unchanged
```

**08-csv-to-json · ollama::qwen3:8b** (loop stop)

```
PASS contacts.csv unchanged
FAIL contacts.json has the expected records, sorted by name
    Unexpected end of JSON input
```

