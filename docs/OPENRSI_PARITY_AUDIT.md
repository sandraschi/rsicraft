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
