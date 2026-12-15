# OpenRSI Parity Audit

**Date:** 2026-12-01 | **Compared against:** `FrontisAI/OpenRSI` at its last commit (2026-09-17) and arXiv:2607.28568v1 | **rsicraft:** v0.3.1 plus the three fixes of this date.

This page answers three questions: why rsicraft "did not really work", how much of the paper and the released code it implements, and whether anything it does deserves to be called recursive self-improvement. It adds to [FRONTIS_PARITY_PLAN.md](FRONTIS_PARITY_PLAN.md); it does not replace it.

## 1. Short answers

- **Why it did not work:** three defects in the harness, not in the idea. All three are fixed and measured below.
- **How much of the paper it implements:** the outline of the test-time search (four operators, a card store, weighted parent selection) and nothing of the part the paper is about (training the operators). About a quarter of the search harness, none of the training stack, none of the benchmarks.
- **Does it do RSI:** no. It does not do meta-evolution either. No model has ever been trained by it. It is a small evolutionary code-search tool whose search currently adds a few percent over the model's first draft.

## 2. What was broken (found and fixed 2026-12-01)

| # | Defect | Evidence | Fix |
| :--- | :--- | :--- | :--- |
| 1 | Thinking was never bounded. The reasoning hint was only sent when `RSICRAFT_REASONING_EFFORT` was set, so a local reasoning model spent all 12,288 completion tokens thinking and returned no answer. Campaigns aborted with zero steps. | `amp-v2-qwen9b-rerun` (2026-11-21): 0 steps on both tasks. Reproduced: 52,738 characters of reasoning, empty content, `finish_reason` length. With the hint, same binary: `gemma4:12b` 6 of 6 steps, `qwen3.8:27b` 6 of 6 steps in 48 s. | `reasoning_effort: none` is the default. `default` sends no hint. A server that rejects the field gets the request again without it. |
| 2 | The operator prompts worked against quality-scored tasks. IMPROVE was told to "increase execution speed", and neither IMPROVE nor CROSSOVER was shown what its parents had scored. The reference harness shows code plus feedback for every parent. | Children ran in a median 223 ms of a 3 s allowance. Only 7 of 34 IMPROVE and CROSSOVER children beat their parent. | Prompts name the task score as the goal; IMPROVE and CROSSOVER get each parent's status, score and evaluator output. |
| 3 | The local sandbox picked the oldest Python, not the newest. uv directory names were sorted as text, so `cpython-3.8.20` beat `cpython-3.13.5`. | The evaluator process ran `cpython-3.8.20` (end of life since October 2024). | Version-number ordering. |

Two script defects were fixed on the way: `bench-models.ps1` logged the wrong task count when one task was selected, and `bench-analyze.ps1` divided by a first card that ran but scored zero (amplification 11,682).

### Effect of fix 2, measured

Same model (`qwen3.8:27b`, thinking off), same tasks (maxcut, schedule, tsp from pack-v2), 8 steps, 2 trials each, local sandbox. Only the prompts differ.

| | Old prompts | New prompts |
| :--- | ---: | ---: |
| IMPROVE and CROSSOVER children that beat their parent | 7 of 34 (21%) | 16 of 31 (52%) |
| Runs whose best card is a first-generation DRAFT | 2 of 6 | 0 of 6 |
| Median evaluation time of a working card | 223 ms | 1,626 ms |
| Mean best score, maxcut | 37.33 | 39.39 |
| Mean best score, schedule | 250.44 | 252.22 |
| Mean best score, tsp | 117.19 | 118.70 |
| Median amplification (best / first working) | 1.05 | 1.03 |

Read this plainly. The operators now behave like operators: half the children improve on their parent, and the best card is always a product of search. The size of the gain is still a few percent, the sample is two trials per task, and the amplification gate of 1.5 is nowhere near met. During the second half of the run another client was using the same Ollama server, which made steps slower but does not change scores.

Not fixed: `rsi-qwen9b` (a community 9B fine-tune served with `presence_penalty 1.5`) runs all its steps with thinking off but writes rambling, self-contradicting programs: 1 working card in 6. It is the wrong model for this, whatever the harness does. `qwen3.8:27b` at 8 s per step is the model to use on Goliath.

## 3. Component by component

"Reference" is what the released code does, read from `OpenMLE-Evo`, `OpenMLE-ERL` and `OpenMLE-Gym`. The reference search runtime is a vendored and extended AIRA-Dojo.

### Test-time search (OpenMLE-Evo)

| Component | Reference | rsicraft | Parity |
| :--- | :--- | :--- | :--- |
| Operators | DRAFT, IMPROVE, DEBUG, CROSSOVER | The same four | Yes |
| What an operator sees | Task, data description, parent code, parent feedback (score and execution output), plus experience memory | Task, parent code, and since today the parent result | Partial |
| Experience memory in the prompt | Up to 3 ancestors and 3 siblings for IMPROVE, 2 and 2 for CROSSOVER, up to 8 related cards for DEBUG; method family, error signature, a strategy board | None. Cards are stored and displayed but never shown to the model | No |
| Parent selection | score 1.0, delta 0.4, novelty 0.25, min-max normalised | 0.50, 0.35, 0.15 composite utility | Roughly |
| Schedule | Generations of 5 individuals, crossover probability 0.5, fresh-draft probability, debug depth up to 10 | Fixed DRAFT, IMPROVE, DEBUG, CROSSOVER cycle | No |
| Search length | 800 steps, 12 h per task, 2 h per candidate execution | 4 to 12 steps, 60 s per candidate | No |
| Model budget | 32,768 completion tokens, thinking on, temperature 0.6, SGLang | 12,288 tokens in a 16k context, thinking off, Ollama | No, by necessity |
| Asynchronous search (Evo-Max) | Steady-state workers over several GPUs, task playbooks (EEMA skills) | None | No |
| Candidate programs | Whole ML pipelines that train a model and write a submission | One function on a toy task | No |
| Checkpoint and resume | Journal with resume | SQLite store that keeps every card | Roughly |

### Training (OpenMLE-ERL)

| Component | Reference | rsicraft | Parity |
| :--- | :--- | :--- | :--- |
| SFT on executed rollouts | Rollout, selection and supervised training code; 26.3k released traces | The trace export writes re-synthesised prompts, not the ones the model saw; `train_lora.py` has never been run | No |
| Execution-grounded RL | Asynchronous rollouts with rewards from execution, on the SLIME framework; validated by the authors on eight H200 GPUs | Nothing | No |
| Trained model | Frontis-MA1-35B and 30B, plus SFT-only checkpoints added on Hugging Face in mid-October 2026 | None | No |
| Serving a trained adapter | SGLang with weight sync after each optimiser step | Missing | No |
| Promotion test | Benchmark comparison | `rsi_promote_gate` (A/B of two aliases, Welch t), never used on a trained model | Code only |

### Environments and benchmarks (OpenMLE-Gym)

| Component | Reference | rsicraft | Parity |
| :--- | :--- | :--- | :--- |
| Tasks | A constructed MLE task corpus (OpenMLE-Tasks), deduplicated against the evaluation sets | 11 hand-written tasks in two packs | No |
| Benchmarks | MLE-Bench Lite (22 tasks), NatureBench Lite (10 tasks) | Neither is wired up | No |
| Sandbox | GPU sandbox service with a router | Local process or a CPU Docker image | Different scope |

### What rsicraft has that the reference does not

One Rust binary with a desktop studio, CLI and MCP server; a single-file store with lineage and diffs; classified model-server errors with fixes; an honest amplification gate before any training. These are product qualities. They are not research results.

## 4. Can any of it be called RSI?

The paper's own ladder has three rungs, and the paper claims the second one once.

| Rung | Needs | rsicraft today |
| :--- | :--- | :--- |
| Evolution | A fixed model searches programs with execution feedback | Yes, on toy tasks, with gains of a few percent |
| Meta-evolution | The search traces train the model that searches | No. No training run exists |
| RSI | Each improved model improves the process that produces the next | No. Nobody has shown this, the paper included |

Calling rsicraft "RSI on a 4090" is wrong today. The accurate description is "local evolutionary code search, modelled on the search half of OpenMLE". The name is an aim, not a description.

Neither does the paper show RSI on a 4090. Its 4090 figure is the test-time budget for running the search (12 h per task, 12 GB cap for the candidate's own training). The model was trained once, on server hardware (the released RL path was validated by the authors on eight H200 GPUs), and the search harness stayed fixed.

## 5. What would earn the name, in order

1. **Experience memory in the prompts.** The largest missing piece of the search; the reference ships a config that switches it off as its ablation. Ancestors, siblings and a failure signature, within the 16k context.
2. **Real schedule.** Generations with a crossover probability and a debug chain, in place of the fixed four-step cycle; then 50 to 100 steps per run, not 8.
3. **Rerun the amplification gate** on `qwen3.8:27b` with at least 3 trials. If the median stays under 1.5, stop here and call the product a search tool.
4. **One measured generation.** Export real prompts, QLoRA a 9B-class model on the traces of the 27B search (this is distillation and must be called that), serve it, run the promotion gate on the held-out tasks.
5. Only if step 4 shows a gain: the second generation, trained on the first one's own traces. That, and nothing before it, is the start of a recursive loop.

Status of this list after the afternoon of 2026-12-01: items 1 and 2 are built (v0.4.0) and item 3 was run. Section 6 has the result. It changes the order: the next thing is harder tasks, not training.

A shorter route to an honest result: the released `OpenMLE-SFT-Traces` dataset (about 26.3k traces) can bootstrap step 4 without waiting for rsicraft's own data. Check the dataset card's licence first; the OpenRSI code is CC BY-NC 4.0.

## 6. Gate run with experience memory and the new schedule (2026-12-01, afternoon)

Two arms, run side by side on the same Ollama server: `qwen3.8:27b`, thinking off, all five pack-v2 tasks, 3 trials, 16 steps, 30 s per candidate, local sandbox.

- **New:** v0.4.0 search (experience memory, state-driven schedule).
- **Control:** the binary of commit 39a5a89 (same prompts, fixed DRAFT, IMPROVE, DEBUG, CROSSOVER cycle, no memory).

Every number below is **held out**: the first working card and the best card of each run were scored again on instances no search step saw (`scripts/bench-holdout.ps1`, seed offset 1000). Raw data: `D:\Dev\repos\temp\rsi_gate_new` and `rsi_gate_control` on Goliath, each with `results.csv` and `holdout.csv`.

### What holds up

| | New | Control |
| :--- | ---: | ---: |
| Runs whose best card beats the first working card, held out | 14 of 15 | 15 of 15 |
| Median held-out amplification (best / first working) | 1.21 | 1.12 |
| Steps that produced a working card | 202 of 240 | 186 of 240 |

Search works, and the gain is not a fit to the search's own test instances: in 29 of 30 runs the program the search ends with is better than the first working one on unseen instances, and the held-out scores sit where the in-search scores sat.

### What does not

Mean held-out score of the best card, per task (3 trials each):

| Task | New | Control |
| :--- | ---: | ---: |
| classify | 80.08 | 79.75 |
| maxcut | 39.26 | 40.04 |
| regression | 87.11 | 88.24 |
| schedule | 259.86 | 261.21 |
| tsp | 120.43 | 120.58 |

**Experience memory and the new schedule made no measurable difference to where the search ends.** The new arm is ahead on one task and behind on four, and every gap is smaller than the spread between trials of the same arm. Its higher amplification is an artefact: with the new schedule a failed first draft is repaired at once, and that repaired program is often a weaker first working card than the control's (maxcut first card 29.4 against 36.8 on average), which inflates the ratio without raising the end point.

Two things follow.

1. **Amplification is the wrong gate.** It is a ratio of raw scores to a first card that the schedule itself changes. It rewards a bad start. The comparison that means something is the held-out score of the final best card, between arms, against the spread between trials. The 1.5 gate in the plan should be read as retired.
2. **pack-v2 is too easy to tell search variants apart.** Both arms land on the same plateau on every task (about 40 on maxcut, 262 on schedule, 120 on tsp, 80 on classify). A 27B model reaches that plateau within 16 steps with either harness, so there is no room left in which better memory or scheduling could show. This says nothing about whether they would help on hard tasks; the reference's own evidence for them comes from 12-hour searches on real ML competitions.

Memory and the schedule stay in as the default: they follow the reference design, cost nothing measurable here, and the share of steps that yield a working card is a little higher (84% against 78%, not tested for significance). They are not claimed as an improvement.

### What this makes rsicraft

A local program-search tool that reliably returns a better program than the model's first working answer, checked on unseen instances. On the five test tasks the median gain over the first working program is 12 percent (control) to 21 percent (new), ranging from a few percent to more than double when the first answer is poor. That is useful and it is real. It is not self-improvement of any kind: the model is the same at the end as at the start.

### Next, in order

1. **Tasks with headroom.** Problems where a 27B model's first answer is far from what is reachable and 16 steps do not saturate: larger instances, tighter limits, or a user's own function with its own benchmark. Without them no change to the search can be measured, and training on traces from saturated tasks would teach nothing.
2. **Bring your own function.** The useful product path: point rsicraft at an existing function and a scoring script, get back a better one with a held-out check built into the tool (today the check is a bench script).
3. **Fix the repeating DEBUG step.** After a failed repair the next repair often proposes the same fix again.
4. Only then the training question of section 5, and only on tasks from item 1.

## 7. pack-v3: tasks with headroom (2026-12-01, evening)

Section 6 ended on a pack that saturates. `tasks/pack-v3` is the answer to that: three tasks scored against a bound, so the score has an absolute meaning and a known distance to what is reachable.

| Task | Score | A plain first answer | Reachable |
| :--- | :--- | ---: | ---: |
| `jobshop` | 100 * lower bound / makespan, 20 jobs on 10 machines, 2 s | about 70 (dispatching rule) | the bound is usually not reachable; high 80s were seen |
| `tsp-large` | 100 * expected optimal length / length, 400 points, 2 s | about 76 (nearest neighbour) | a little under 100 |
| `circles` | 100 * sum of radii / packing bound, 26 and 31 circles, 3 s | about 83 (grid) | about 96 (best known arrangements) |

Run: v0.4.0 search, `qwen3.8:27b`, 3 trials, 24 steps, 30 s per candidate. The machine restarted after four runs; the rest were run after the restart, each run from its own empty database. `scripts/bench-curve.ps1` prints the table: best score after a third, two thirds and all of the cards, then the built-in held-out check.

| Run | First | After 8 | After 16 | Final | First, held out | Final, held out | Verdict |
| :--- | ---: | ---: | ---: | ---: | ---: | ---: | :--- |
| circles 1 | 87.68 | 88.06 | 88.06 | 88.06 | 89.33 | 89.38 | improved |
| circles 2 | 82.72 | 89.33 | 89.88 | 90.77 | 86.98 | 92.09 | improved |
| circles 3 | 15.73 | 82.72 | 82.72 | 82.72 | 14.96 | 86.98 | improved |
| jobshop 1 | 83.30 | 83.30 | 83.30 | 83.30 | 77.26 | 77.26 | no better card |
| jobshop 2 | 63.31 | 85.61 | 89.42 | 89.42 | 65.45 | 83.97 | improved |
| jobshop 3 | 71.55 | 83.03 | 83.03 | 83.03 | 68.10 | 73.84 | improved |
| tsp-large 1 | 88.23 | 90.32 | 90.32 | 90.32 | 90.01 | 92.61 | improved |
| tsp-large 2 | 88.53 | 88.53 | 88.53 | 88.53 | 89.51 | 89.51 | no better card |
| tsp-large 3 | 88.23 | 88.86 | 90.31 | 90.31 | 90.01 | 92.32 | improved |

What it shows:

- **There is headroom, and the search does not use it.** Final scores sit well under what is reachable (circles 83 to 91 against about 96, tsp 88 to 90 against the high 90s). The stall is the search, not the task.
- **Six of nine runs reached their final score within the first eight cards** and gained nothing in the sixteen steps after. Only three runs were still improving later. More steps of the same search buy little.
- **Trials differ widely** (circles 82.72 to 90.77, jobshop 83.03 to 89.42). Unlike pack-v2, this pack can tell a better search from a worse one, given enough trials.
- **The held-out instances are not equally hard.** The same jobshop card scores 83.30 in search and 77.26 held out. Compare first and final within the held-out column, never across columns.

This is the pack on which a change to the search can be measured. The first such measurement, the v0.4.0 search against the fixed cycle without memory, is recorded below when its control run is complete.

### Memory and the new schedule on pack-v3, against the fixed cycle

Control: the binary of commit 39a5a89 (fixed DRAFT, IMPROVE, DEBUG, CROSSOVER cycle, no experience memory), same model, 3 trials, 24 steps, run the same evening. Raw data: `D:\Dev\repos\temp\rsi_v3_control`.

Held-out score of the final best card, three trials each:

| Task | v0.4.0 search (memory, state-driven schedule) | Mean | Fixed cycle, no memory | Mean |
| :--- | :--- | ---: | :--- | ---: |
| circles | 89.38, 92.09, 86.98 | 89.48 | 87.96, 92.56, 91.98 | 90.83 |
| jobshop | 77.26, 83.97, 73.84 | 78.36 | 84.26, 84.54, 84.26 | 84.35 |
| tsp-large | 92.61, 89.51, 92.32 | 91.48 | 90.01, 89.38, 91.06 | 90.15 |

During the search the picture is the same: mean final score over the nine runs is 87.39 for the v0.4.0 search and 89.99 for the fixed cycle.

**On tasks with headroom, experience memory and the state-driven schedule do not help, and on job shop they may hurt.** The old cycle is ahead on two tasks and behind on one. With three trials no single gap is statistically safe (job shop, the largest at 6 points, gives a Welch t of about 2 on 2 degrees of freedom), so the claim is the weak one: there is no evidence of a benefit in two benchmarks, and one hint of a cost.

Likely reasons, not yet tested one by one: in a 24-step run the new schedule spends three steps on opening drafts, about one step in seven on a fresh draft and up to three on each stubborn failure, which leaves fewer steps for refining the best line; and the memory lengthens every prompt for a 27B model working in a 16k context.

What follows from it:

- The reference design is not a free win at this scale. Its evidence comes from 800-step searches with a trained model; nothing here contradicts that, and nothing here supports copying it into a 24-step search with a general model.
- The two changes should be separated before either is kept as the default: schedule alone (`RSICRAFT_SCHEDULE=cycle` already switches it) and memory alone (which has no switch yet).
- Both arms stall early. That, not the choice between these two harnesses, is where the reachable gain is.

## 8. Defaults after the measurements (2026-12-15)

Sections 6 and 7 gave no evidence that experience memory or the state-driven schedule improve the search, and one hint of a cost. A default should be something that has been shown to help, so:

| Part | Default | Switch |
| :--- | :--- | :--- |
| Campaign schedule | Fixed DRAFT, IMPROVE, DEBUG, CROSSOVER cycle | `RSICRAFT_SCHEDULE=adaptive` for the state-driven schedule, which also aims DEBUG at the card that just failed |
| Experience memory, and the `approach:` comment it needs | Off | `RSICRAFT_MEMORY=on` |

The default search is now the control arm of sections 6 and 7 again, prompt for prompt. v0.4.0, the published pre-release, still has both parts on.

The two parts were only ever measured together. They are being measured apart on pack-v3 (24 steps, 3 trials each, `qwen3.8:27b`): memory alone, schedule alone, and the plain search once more as a replication of the control. The result is appended here when the runs are complete. A part goes back to being the default only if it beats the plain search by more than the spread between trials.

### Result: each part on its own (2026-12-15)

pack-v3, `qwen3.8:27b`, 24 steps, 3 trials per arm, one binary (commit 08872f5) with the switches set per arm. Held-out score of the final best card. "Plain" pools this day's replication with the control of section 7 (6 trials); "both" is the v0.4.0 run of section 7. Raw data: `rsi_v3_memory`, `rsi_v3_adaptive`, `rsi_v3_plain` beside the earlier directories, each with `curve.csv`.

| Task | Plain (6 trials) | Memory alone | Schedule alone | Both |
| :--- | :--- | :--- | :--- | :--- |
| circles | 46.06, 91.13, 88.91, 87.96, 92.56, 91.98 | 88.01, 90.67, 90.25 | 88.18, 90.40, 87.22 | 89.38, 92.09, 86.98 |
| median | 90.02 | 90.25 | 88.18 | 89.38 |
| jobshop | 84.26, 84.71, 83.97, 84.26, 84.54, 84.26 | 85.91, 67.32, 90.70 | 93.06, 83.97, 83.84 | 77.26, 83.97, 73.84 |
| median | 84.26 | 85.91 | 83.97 | 77.26 |
| tsp-large | 89.38, 91.72, 30.61, 90.01, 89.38, 91.06 | 88.45, 91.68, 89.38 | 90.17, 89.56, 89.38 | 92.61, 89.51, 92.32 |
| median | 89.70 | 89.38 | 89.56 | 92.32 |

**Neither part beats the plain search by more than the spread between trials, on any task.** By the rule set above, both stay opt-in.

- Memory alone: level with plain on circles and tsp. On job shop it produced the second-best run of the day (90.70) and the worst (67.32).
- Schedule alone: level with plain on circles and tsp. On job shop one run reached 93.06, the best held-out job-shop score of all arms; the other two are where plain is.
- Both together remain the weakest on job shop and the strongest on tsp. With three trials neither is safe to read.
- Plain is remarkably steady on job shop (83.97 to 84.71 in six trials): it finds the same kind of solution every time. The two parts make job shop runs spread out in both directions. That is what exploration looks like, and at three trials it cannot be told apart from noise.

### A second finding: programs that sit on the time limit

Two plain runs fell apart held out, and not because of the search arm:

- circles, trial 1: 93.29 in search, the highest circles score of any run, and 46 held out, three times out of three. The program is tuned for 26 and 31 circles and runs over the 3 second limit on one of the unseen sizes.
- tsp-large, trial 3: 90.25 in search, then 29.89, 30.61 and 91.12 in three held-out checks of the same card. The program has no clock in it, needs about 1.5 seconds on the search instances and goes over 2 seconds on some unseen ones, depending on the load of the machine.

The held-out check did its job: both programs would have been handed over as the best, and both are unreliable. Two consequences for the tool:

1. One held-out run is not enough for a program near a time limit. The check should run more than once and report the worst case.
2. The search has no reason to prefer a program with a margin. The evaluators print the time per instance; a search that kept the faster of two equal scores, or a task text that asks for a margin, would not hand over a program that works two times in three.
