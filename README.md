# rsicraft

**Goal: recursive self-improvement of a small language model, locally, on one RTX 4090.** rsicraft is a Rust reimplementation and test bench for the self-improvement ladder of **Frontis-MA1** ([arXiv:2607.28568](https://arxiv.org/abs/2607.28568), July 2026; Horizon Research, Frontis.AI and Tsinghua University; code at [FrontisAI/OpenRSI](https://github.com/FrontisAI/OpenRSI)). A local model searches for better programs; the records of that search are meant to train the next version of the model, which then searches again.

**Where it stands (2026-12-01): rung 1 works, rung 2 has not been run yet.** Details below, without spin. An audit against the released OpenRSI code is in [docs/OPENRSI_PARITY_AUDIT.md](docs/OPENRSI_PARITY_AUDIT.md): rsicraft implements the outline of the paper's search and none of its training, and nothing it does today is recursive self-improvement.

> **Owner's Manual (Read on iPhone / Tablet / Desktop)**: Download the [**EPUB 3 e-book**](https://github.com/sandraschi/rsicraft/releases/download/v0.4.0/rsicraft-manual-v0.4.0.epub) (Apple Books, Kindle, Kobo, Calibre) or the [**Print-Ready A5 PDF**](https://github.com/sandraschi/rsicraft/releases/download/v0.4.0/rsicraft-manual-v0.4.0.pdf) ([source files](docs/booklet/)).

![Lineage view: every candidate of a 12-step search with its parents. The best program (CROSSOVER, score 27.38) came from combining two earlier working candidates.](docs/screenshots/lineage.png)

## The ladder

The Frontis-MA1 paper describes three rungs. rsicraft follows the same ladder.

| Rung | What gets better | Status in rsicraft |
| :--- | :--- | :--- |
| 1. Evolution | The programs. A fixed model writes, tests, repairs and combines candidates with four operators (DRAFT, IMPROVE, DEBUG, CROSSOVER) and execution feedback. | **Works.** Verified with live local models (Ollama, LM Studio, llama-server), local and Docker sandboxes. |
| 2. Meta-evolution | The model. Successful search steps become training data; a LoRA adapter is trained on the small model; an A/B test promotes it only if it searches clearly better. | **Built, not yet run.** Trace export, `sandboxes/train_lora.py` and the promotion gate (Welch t of 2 or more) exist. No model generation has been trained. |
| 3. RSI | The process. Each promoted model produces the data for its successor, generation after generation. | **Not attempted.** No published system has shown this; the paper does not claim it either. |

Before training, rsicraft requires that search actually finds something the model did not produce on its first try: the **amplification gate**, median (best score / first working score) of 1.5 or more over 3 trials. Training on searches that add nothing would only teach the model its own first answers.

- pack-v1 (six textbook algorithm tasks, 35B models): median amplification 1.18. Gate not passed. Frontis-MA1-35B showed no advantage over its base model on these tasks ([report](docs/BENCH_MODELSWAP_V2.md)).
- pack-v2 (five heuristic tasks, `rsi-qwen9b`): the first run was invalid because of a code-extraction bug ([report](docs/BENCH_AMP_V2.md)). The bug is fixed. The rerun (2026-11-21) aborted with zero steps because the model spent its whole completion budget thinking. Since 2026-12-01 thinking is off by default, the operator prompts aim at the task score and show each parent's result, and steps run: `qwen3.8:27b`, 8 steps, 3 tasks, 2 trials gave a median amplification of 1.03, with 16 of 31 IMPROVE and CROSSOVER children beating their parent (7 of 34 before). **Gate still not passed.** `rsi-qwen9b` is not usable for this (1 working card in 6). No training until a pack passes the gate.
- pack-v2 again, all five tasks, 16 steps, 3 trials, scored on held-out instances (2026-12-01, afternoon; [audit, section 6](docs/OPENRSI_PARITY_AUDIT.md#6-gate-run-with-experience-memory-and-the-new-schedule-2026-12-01-afternoon)): in 29 of 30 runs the program the search ends with beats the first working one on instances the search never saw. That part is real. Experience memory and the new schedule made **no measurable difference** against the old fixed cycle: both arms end on the same plateau on every task. pack-v2 is too easy to tell search variants apart, and the amplification ratio turned out to be a poor gate (a weak first card inflates it). Next: tasks with headroom, and pointing the search at a user's own function.
- pack-v3 (job shop, 400-point TSP, circle packing; scored against a bound, 24 steps, 3 trials, 2026-12-01 evening; [audit, section 7](docs/OPENRSI_PARITY_AUDIT.md#7-pack-v3-tasks-with-headroom-2026-12-01-evening)): these tasks have headroom and the search stalls well below it, in six of nine runs within the first eight programs. Against the old fixed cycle the v0.4.0 search (experience memory, state-driven schedule) is **not better**: behind on two tasks, ahead on one, mean held-out score on job shop 78.4 against 84.4. With three trials that is no proof of harm, and it is no evidence of benefit either. Since 2026-12-15 both are opt-in (`RSICRAFT_SCHEDULE=adaptive`, `RSICRAFT_MEMORY=on`) and the plain fixed cycle is the default again. Measured on its own the same day, neither beats the plain search by more than the spread between trials, so both stay opt-in ([audit, section 8](docs/OPENRSI_PARITY_AUDIT.md#8-defaults-after-the-measurements-2026-12-15)). The same runs showed something else: two "best" programs that sat on the time limit scored 93 and 90 during the search and then failed on unseen instances. The held-out check caught both.

The dated plan and every open item: [docs/FRONTIS_PARITY_PLAN.md](docs/FRONTIS_PARITY_PLAN.md).

## What the paper did, and what rsicraft takes from it

Frontis-MA1 trained the four operators (supervised fine-tuning, then reinforcement learning on executed results) and ran a long search harness that keeps experience cards and picks parents by score, gain and novelty. On MLE-Bench Lite, with 12 hours on one RTX 4090 per task, swapping the base model for Frontis-MA1-35B in the same harness raised the medal rate from 39.4% to 60.6%. The authors trained one generation, kept the search harness fixed, and state that they do not claim general recursive self-improvement.

rsicraft reimplements the ideas in Rust: the operator set and sampling temperatures (0.70 / 0.40 / 0.20 / 0.50), experience cards with lineage, parent selection by utility = 0.50 x score + 0.35 x gain + 0.15 x novelty, and model generations with a promotion test. It contains no OpenRSI code (that is CC BY-NC 4.0; rsicraft is MIT or Apache-2.0). Its own additions: one local binary with a desktop studio, CLI and MCP server, a SQLite archive, Docker isolation, classified model-server errors, and the benchmark tooling. Older roots of the approach: FunSearch (2023) and AlphaEvolve (2025) from Google DeepMind.

## The studio

| Evolutionary Studio | Experience cards |
| :---: | :---: |
| [![Studio page: best score, archive, model server, operator buttons and the score trajectory](docs/screenshots/studio.png)](docs/screenshots/studio.png) | [![Cards page: each candidate with operator, status, score, gain over its parent and code hash](docs/screenshots/cards.png)](docs/screenshots/cards.png) |
| **Built-in help** | |
| [![Help page: the 10-tab manual, starting with Start here](docs/screenshots/help.png)](docs/screenshots/help.png) | |

The screenshots show a real search, not demo data: 12 steps on the `primes` task with `llama3.2:3b` on Ollama in the local sandbox. A 3B model writes broken code often, which is why most cards are `RUNTIME_ERROR`; the search kept the three that worked and built on them. Regenerate with `scripts\capture-screenshots.ps1`.

## Install

Since v0.4.0 (2026-12-01, a preliminary release) there are downloads on the [releases page](https://github.com/sandraschi/rsicraft/releases): `rsicraft-0.4.0-setup.exe` (per-user installer, the simplest way in), the plain `rsicraft-app.exe` and `rsicraft.exe`, and the `.mcpb` bundle for Claude Desktop. The executables are not code-signed, so Windows SmartScreen asks before the first start. You also need a local model server (Ollama, LM Studio or llama-server) and Python 3 or Docker for the sandbox.

From a checkout on Windows:

```powershell
cargo build --release
powershell -NoProfile -ExecutionPolicy Bypass -File scripts\install-craft.ps1
```

That installs the studio and the CLI (Start Menu shortcut, CLI on the user PATH). `-RegisterClients` also registers the MCP server with the IDEs that are installed (`-Clients cursor,claude-desktop` limits the list), and `-Mcpb` installs the Claude Desktop extension bundle. Manual MCP setup: [INSTALL.md](INSTALL.md).

## Quickstart

```powershell
# 1. Try it without a model (the demo provider invents scores)
rsicraft --db demo.db demo-seed
rsicraft --db demo.db campaign --task-id opt-synth --steps 4 --provider demo --sandbox-mode demo

# 2. Connect a local model and check it; it must say OK
$env:RSICRAFT_LLM_URL = 'http://127.0.0.1:11434'   # Ollama; LM Studio is :1234
$env:RSICRAFT_MODEL   = 'qwen2.5-coder:7b'
rsicraft probe

# 3. A real search
rsicraft task upsert --task-id primes --name "Prime count" `
  --description "Write solve(n) returning the number of primes below n, as fast as possible. Standard library only." `
  --evaluator-file tasks\pack-v1\primes.py
rsicraft campaign --task-id primes --steps 8 --provider llama --sandbox-mode local
rsicraft frontier --task-id primes

# 4. Watch it in the studio
rsicraft-app --task primes --page lineage
```

The local sandbox runs model-written code as you. For anything you would not run yourself, build `sandboxes/Dockerfile.evaluator` and use `--sandbox-mode docker` (no network, read-only, no privileges, memory and CPU limits).

## Bring your own function

Point rsicraft at a function you already have and a script that scores it. It records your function as the baseline, searches for a better one, and then scores both on instances the search never saw, so you know whether the gain is real.

```powershell
rsicraft --llama-url http://127.0.0.1:11434 --model qwen3.8:27b optimize `
  --task-id binpack `
  --description-file examples\binpack\description.txt `
  --evaluator-file examples\binpack\evaluator.py `
  --code-file examples\binpack\my_pack.py `
  --steps 10 --out better_pack.py
```

`examples/binpack` is a naive bin-packing function (fill the open bin, start a new one when an item does not fit). Run of 2026-12-01 on Goliath, `qwen3.8:27b`, 10 steps, local sandbox:

| | During the search | Held out |
| :--- | ---: | ---: |
| Your function (baseline) | 73.10 | 74.69 |
| Best program found | 98.46 | 98.19 |

Verdict `improved`: the gain carries over to unseen instances. The score is 100 times the lower bound on the number of bins divided by the bins used.

What you write is the evaluator: a Python script that imports `candidate`, calls its function on a few instances and prints one `RSI_METRIC_JSON={"status": "SUCCESS", "score": ...}` line. Build the instances from seeds shifted by `int(os.environ.get("RSI_SEED_OFFSET", "0"))`, as `examples/binpack/evaluator.py` does; without that the held-out check answers `not_supported`, because it would only score the same instances again. `rsicraft holdout --task-id <id>` repeats the check for any task. Both verbs are MCP tools too (`rsi_optimize`, `rsi_holdout`). The studio has no page for them yet.

## When the model server fails

Every failure is reported, never swallowed: `[llm:<class>] what happened | fix: what to do`. Campaigns check the server and model first and stop at once on setup problems (unreachable, unknown model, missing key, bad address); per-step problems (budget exhausted, no code, timeout, context overflow) are recorded with their class. `rsicraft probe` lists the models a server offers, warns when the context window is too small, and finds Ollama or LM Studio on the usual ports when nothing answers at the configured address. All twelve classes and their fixes: [Troubleshooting](docs/GUIDE.md#9-troubleshooting).

## Three ways to use it

| | Start with | For |
| :--- | :--- | :--- |
| Desktop studio | `rsicraft-app` | Watching runs, the lineage graph, code and diffs of every candidate |
| Command line | `rsicraft --help`, `rsicraft help-tabs` | Scripts and benchmarks; every verb accepts `--json` |
| MCP server | `rsicraft mcp` | Letting Claude or another agent drive searches and the training steps |

All three share one engine and one SQLite database (`%LOCALAPPDATA%\rsicraft\rsicraft.db`, or `--db` / `RSICRAFT_DB`).

## Documentation

| Document | Contents |
| :--- | :--- |
| [docs/GUIDE.md](docs/GUIDE.md) | The manual: what RSI is, what this is based on, quickstart, connecting a model, writing tasks, every error. Same text as the studio Help page and `rsicraft help-tabs` |
| [docs/FRONTIS_PARITY_PLAN.md](docs/FRONTIS_PARITY_PLAN.md) | Ladder status, plan and gates |
| [docs/OPENRSI_PARITY_AUDIT.md](docs/OPENRSI_PARITY_AUDIT.md) | Audit of 2026-12-01: what was broken, component-by-component comparison with the OpenRSI code, and what would earn the name RSI |
| [docs/BENCH_MODELSWAP_V2.md](docs/BENCH_MODELSWAP_V2.md), [docs/BENCH_AMP_V2.md](docs/BENCH_AMP_V2.md) | Benchmark reports |
| [INSTALL.md](INSTALL.md), [docs/CONFIGURATION.md](docs/CONFIGURATION.md), [docs/TROUBLESHOOTING.md](docs/TROUBLESHOOTING.md) | Setup, settings, incidents |
| [docs/PRD.md](docs/PRD.md), [docs/ARCHITECTURE.md](docs/ARCHITECTURE.md), [docs/DEVELOPMENT.md](docs/DEVELOPMENT.md), [docs/TOOLS.md](docs/TOOLS.md) | Requirements, design, build, MCP tool schemas |

Opinion and outreach pieces, not documentation (some numbers in them are illustrative): [docs/BOSTROM_YUDKOWSKY_AND_RSI_REALITY.md](docs/BOSTROM_YUDKOWSKY_AND_RSI_REALITY.md), [docs/TSINGHUA_OPENRSI_TEAM.md](docs/TSINGHUA_OPENRSI_TEAM.md), [docs/LITTLE_TIMMY_EXPLAINS_RSI.md](docs/LITTLE_TIMMY_EXPLAINS_RSI.md), [docs/brochure/](docs/brochure/).

## License

MIT or Apache-2.0, at your option. The Frontis-MA1 weights, if you use them, are under their own CC BY-NC 4.0 licence.
