# RSICraft - Handover

**Date:** 2026-12-16 12:50 | **From:** Claude (Fable 5.2), Claude app cloud session working on Goliath through the desktop bridge | **Covers:** 2026-12-01 to 2026-12-15
**State of the tree:** `main` at `f0c5e93`, clean, in sync with `origin/main`. Nothing running in the background. No open branch.

**Read first:** `docs/OPENRSI_PARITY_AUDIT.md` (sections 1 to 8 are the whole story, with every number), then `README.md`.

## What rsicraft is today

A local evolutionary code search tool: a local model drafts, repairs, improves and recombines programs against a scoring script, and a held-out check says whether the gain is real. It is **not** recursive self-improvement and not meta-evolution. No model has ever been trained by it; `sandboxes/train_lora.py` has never been run. Against the OpenRSI code it implements the outline of the search (OpenMLE-Evo) and none of the training (OpenMLE-ERL).

## What was done

| Commit | What |
| :--- | :--- |
| `5c64414` | Thinking off by default (`reasoning_effort: none`). Before, a reasoning model spent the whole completion budget thinking and campaigns aborted with zero steps. This was why "it did not work". |
| `39a5a89` | Operator prompts aim at the task score and show each parent's result. Local sandbox picks the newest uv Python by version (it ran 3.8.20). |
| `d162f89` | Experience memory, state-driven schedule, `scripts/bench-holdout.ps1`. |
| `77bb9cd` | v0.4.0, published as a GitHub **pre-release** with installer, plain exes, mcpb. |
| `b0fdb2c` | `rsicraft optimize` (bring your own function) and `rsicraft holdout` (held-out check in the tool), `examples/binpack`, `tasks/pack-v3`. Tool count 29. |
| `08872f5` | Plain fixed cycle is the default again; memory and adaptive schedule are opt-in (`RSICRAFT_MEMORY=on`, `RSICRAFT_SCHEDULE=adaptive`). |
| `f0c5e93` | Ablation result written up. |

Gates at `f0c5e93`: `cargo fmt --check`, `clippy -D warnings`, 55 tests, all green locally. The repo has no GitHub Actions workflow.

## What the measurements say

Model for everything: `qwen3.8:27b` on Ollama, about 8 s per step when the GPU is free. `rsi-qwen9b` is unusable (1 working card in 6).

- **Search works and the gain is real.** pack-v2, 16 steps: in 29 of 30 runs the final best program beats the first working one on unseen instances.
- **Bring your own function works.** `examples/binpack`: baseline 73.10, best 98.46 in search; 74.69 against 98.19 held out.
- **Memory and the adaptive schedule do not help.** Together (pack-v2, pack-v3) and each alone (pack-v3, 3 trials): never better than the plain search by more than the spread between trials. That is why both are off by default.
- **pack-v2 saturates; pack-v3 does not.** On pack-v3 the search stalls well below what is reachable, in most runs within the first 8 programs of 24.
- **The amplification gate (1.5) is retired.** It is a ratio to a first card that the schedule itself changes. Use the held-out score of the final best card, between arms, against the spread between trials.
- **Programs on the time limit.** Two "best" programs (93.29 and 90.25 in search) failed held out; one passes the check one time in three. The check caught both.

## Open, in the order I would do it

1. **Held-out check: run three times, report the worst case.** Asked Sandra on 2026-12-15, **not answered, not started.** Small change in `holdout_check` (`crates/rsicraft-core/src/lib.rs`); one run is not enough for a program near a time limit.
2. **Make the search prefer a program with a time margin.** Needs a design choice (keep the faster of two equal scores, or ask for a margin in the task text). Not started.
3. **The early stall on pack-v3.** This is where the reachable gain is. Untested ideas: more steps do little; the DEBUG step repeats the same fix after a failed repair; nothing pushes the search off its first good idea.
4. **Release.** `optimize`, `holdout` and the changed defaults are on `main` only. The v0.4.0 pre-release still ships memory and the adaptive schedule switched on and has neither verb. A 0.4.1 or 0.5.0 would fix that; `scripts/release.ps1 -Publish` needs a version bump and a new `CHANGELOG_LATEST.md`.
5. **Studio page** for `optimize` and `holdout`. They are CLI and MCP only.
6. Training (rung 2) only after item 3, and only on tasks with headroom. The released `OpenMLE-SFT-Traces` could bootstrap it; check the dataset licence.

## Not verified

- The Docker path of the held-out check (`-e RSI_SEED_OFFSET`): written, never run. No `rsicraft-evaluator` image on Goliath.
- The egui studio was not looked at in this period beyond the release smoke.
- Every benchmark has 3 trials per arm (6 for the pooled plain arm). Treat single gaps as weak evidence.

## Traps

- **Pre-commit hook:** it reads a one-line `members = [...]` list through to the next closing bracket and takes `resolver = "2"` for a crate path. rsicraft's `Cargo.toml` now lists members one per line, which passes. The hook is vendored, so other craft repos will hit it on their next manifest change. Not fixed in the template.
- **Ollama is shared.** Other clients load other models during a benchmark and evict yours. Scores are unaffected, step times are not.
- **Goliath restarted mid-benchmark on 2026-12-01.** `scripts/bench-models.ps1` resumes; delete the partial `.db` of the unfinished run first.
- **Time limits and CPU load.** pack-v3 limits are 2 and 3 seconds. Do not run a full release build beside a benchmark; use `-j 4`.
- **bridge calls time out at about 140 s.** Start long jobs detached and poll.
- **advanced-memory vault:** a note write failed on 2026-12-01 with a writer lock. Nothing from this work is in the vault.

## Where the raw data is (Goliath, not in the repo)

`D:\Dev\repos\temp\`: `rsi_gate_new`, `rsi_gate_control` (pack-v2), `rsi_v3_headroom` (v0.4.0, both parts on), `rsi_v3_control` and `rsi_v3_plain` (plain), `rsi_v3_memory`, `rsi_v3_adaptive`. Each has `results.csv`, per-run databases, and `curve.csv` or `holdout.csv`. `rsicraft_fix3.exe` and `rsicraft_ablation.exe` there are the binaries of `39a5a89` and `08872f5`. Safe to delete once the audit is trusted.

## Upstream (checked 2026-12-01, not since)

FrontisAI/OpenRSI: last commit 2026-09-17, no GitHub releases, no second OpenRSI release, no MA2. Hugging Face: SFT-only variants of MA1 added mid-October. arXiv 2607.28568 still v1. No independent replication found.
