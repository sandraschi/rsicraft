# Architecture and Systems Design: RSICraft

**Navigation:** [README](../README.md) · [Product Requirements (PRD)](PRD.md) · [Philosophical Foundations](BOSTROM_YUDKOWSKY_AND_RSI_REALITY.md) · [Tools Reference](TOOLS.md) · [9-Tab Help](../HELP.md)

---

## 1. The 3-Crate Pure-Rust ArtCraft Architecture

RSICraft is architected as an ArtCraft-compliant three-crate Rust workspace enforcing `#![deny(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::todo, clippy::unimplemented)]` across all production binaries:

```mermaid
flowchart TD
    subgraph L3["L3: crates/rsicraft-app (Native GPU Desktop Studio)"]
        UI["eframe / egui 0.37 Native Studio\nBézier Lineage DAG | Spark Chart | VRAM Gauge"]
    end

    subgraph L2["L2: crates/rsicraft-mcp (CLI & MCP Stdio Server)"]
        CLI["Clap CLI (--json / tabular)"]
        MCP["MCP 2026-07-28 Stdio Server (29 Tools)"]
    end

        subgraph L1["L1: crates/rsicraft-core (Engine and Store)"]
        BUS["Command::dispatch Command Bus"]
        
        subgraph R1["Rung 1: Evolution Engine"]
            OPS["4-Operator Engine\nDRAFT | IMPROVE | DEBUG | CROSSOVER"]
            SBX["Multi-Trial SandboxRunner\nRepeated Runs | Mean & Std Dev | Docker / Local"]
            CAS["SQLite WAL + BLAKE3 & Zstd CAS\nComposite Utility U_i Selector"]
        end

        subgraph R2["Rung 2: Self-Evolution Engine"]
            DATA["Dataset Curator\nSFT Positive Deltas | DPO Sibling Pairs"]
        end

        subgraph R3["R3: Operator statistics (advisory)"]
            BANDIT["Per-operator Beta means\nNot sampled | Unused by campaigns"]
        end

        subgraph R4["R4: Train harness and alias gate"]
            TRAIN["LoRA script\nCandidate adapter only | Active model unchanged"]
            GATE["Welch t gate\nTwo served aliases | No adapter load"]
        end
    end

    UI --> BUS
    CLI --> BUS
    MCP --> BUS

    BUS --> OPS
    BUS --> SBX
    BUS --> CAS
    BUS --> DATA
    BUS --> BANDIT
    BUS --> TRAIN
    BUS --> GATE
```

---

## 2. Core Functional Subsystems

### 2.1 Multi-Trial Sandbox Runner (`crates/rsicraft-core/src/sandbox.rs`)
To prevent the evolutionary search loop from selecting measurement noise or transient scheduler fluctuations:
- **Execution Gateway:** The unified `evaluate` entry point accepts candidate source code, task evaluator scripts, and a trial parameter (`trials: u32`, default 1).
- **Compile once, run N times:** The candidate compiles as an rlib (`rustc --crate-type=rlib --crate-name=candidate`). The evaluator compiles to a binary that links that rlib. The binary then runs $N$ times. Evolutionary steps call this with `trials = 1`.
- **Statistical Metric Extraction:** Computes sample mean ($\bar{s}$), sample standard deviation ($s$), and logs `runs_count` directly into the database card telemetry.
- **Air-Gapped Docker Mode:** Evaluates Python candidates inside containers (`sandboxes/Dockerfile.evaluator`) with `--network none`, `--read-only`, `--cap-drop ALL`, `--security-opt no-new-privileges`, `--user 10000:10001`, `--pids-limit 256`, `--memory 4g`, `--cpus 4`, and a 50 ms polling reaper.
- **Held-out check:** `rsi_holdout` runs the same backends with one extra environment variable for the evaluator, `RSI_SEED_OFFSET`. In Docker mode that is `-e RSI_SEED_OFFSET=<n>` before the image name; no other flag changes. A search never sets it.

### 2.2 Content-Addressable Storage and Utility Selector (`store/`)
- **Stigmergic Persistence:** SQLite WAL engine (`schema.sql`) maintains relational tables for `tasks`, `experience_cards`, and materialized `task_frontiers`.
- **Deduplication and Compression:** Candidate source strings are digested via 256-bit **BLAKE3** cryptographic hashing and compressed with **Zstd (level 3)** binary payloads, preventing storage bloat over millions of iterations.
- **Composite Utility ($U_i$):**
  $$U_i = 0.50 \cdot \tilde{s}_i + 0.35 \cdot \tilde{\Delta}_i + 0.15 \cdot \frac{1}{1 + \text{children}_i}$$
  Normalization bounds are calculated strictly over `SUCCESS` nodes to prevent failed cards from flattening selection pressure.

### 2.3 Dataset Curation Engine (`store/dataset.rs`)
- **SFT Trajectory Mining:** Identifies positive evolutionary leaps ($\Delta_i \ge \Delta_{\min}$) and successful `DEBUG` repairs from compiler/runtime errors, packaging them into standardized prompt-completion records.
- **Contrastive DPO Pairs:** Finds sibling branches descending from a common parent node, pairing superior performers with inferior or failed siblings for offline preference alignment.

### 2.4 Operator statistics (`bandit.rs`)
- **Advisory only.** Ranks the four operators by Beta posterior mean plus hand-set biases. It does not draw a Thompson sample.
- **Unused by campaigns.** `campaign_operator` walks the fixed DRAFT, IMPROVE, DEBUG, CROSSOVER cycle (`cycle_operator`), with IMPROVE as the fallback when DEBUG or CROSSOVER has nothing to work on. That is the default again since 2026-12-15. With `RSICRAFT_SCHEDULE=adaptive` (`adaptive_operator`, added 2026-12-01) it follows the state of the search: `INITIAL_DRAFTS` (3) drafts first, a DEBUG chain of at most `MAX_DEBUG_DEPTH` (3) steps on a card that just failed, and otherwise a draw between a fresh DRAFT (15%), CROSSOVER (half of the rest, when two working cards exist) and IMPROVE. The draw is a hash of task, card count and step. In this mode DEBUG is aimed at the card that just failed.
- **Experience memory (opt-in, `RSICRAFT_MEMORY=on`).** `plan_step` appends to every prompt what was tried around the parent (`experience_entries`): earlier children, ancestors, and for a fresh draft the existing drafts, each with operator, status, score, change and either its `approach:` comment or its failure line. At most 8 entries.
- The phase labels in the status payload (`Bootstrapping`, `ErrorRecovery`, `AdaptiveBayesian`) describe that ranking. They do not change the campaign schedule.

### 2.5 Training harness and promotion gate (`trainer.rs` and `lib.rs`)
- **LoRA harness:** `rsi_train_step` exports chat JSONL and runs `sandboxes/train_lora.py`. It produces a candidate adapter or it fails. A dry run changes nothing. Training does not change the active model. The script has not been run end to end on Goliath.
- **No adapter serving.** Nothing converts a LoRA adapter to GGUF or registers an endpoint alias.
- **Welch t gate:** `rsi_promote_gate` runs fresh searches of two aliases the endpoint already serves, interleaved, and promotes the candidate alias only when $t \ge 2$. It refuses the demo sandbox. A loss keeps the task's current alias. It does not roll weights back, because training never installed them.

### 2.6 The 3-Phase Step Pipeline (`plan_step` / `run_step` / `commit_step`)
To prevent multi-minute LLM completions or sandbox runs from holding SQLite database locks:
- **`plan_step` / `plan_evaluate`:** Reads current task frontiers, samples parent candidates, and builds operator prompts in a brief read-only transaction.
- **`run_step` / `run_evaluate`:** Executes inference against the configured OpenAI-compatible server and compiles/runs sandbox evaluation completely off the database lock. Handles reasoning models with a 12,288-token budget, thought-preamble code extraction, and list-nested fence dedenting. A llama answer with no top-level function is `no_code` and is not evaluated.
- **Campaign preflight:** before the first step, a llama campaign calls `preflight`. `config`, `unreachable`, `model_not_found`, and `auth_required` stop the campaign at once. Other failures are counted in `failures_by_kind`. Two failed steps in a row also stop it.
- **`rsi_llm_probe`:** returns `diagnose` (provider, model availability, warnings) and does not fail the call.
- **`commit_step` / `commit_evaluate`:** Acquires an exclusive lock only to store the resulting BLAKE3/Zstd experience card, recompute task utility scores, and update the materialized Pareto frontier.

### 2.7 Desktop Studio Worker Thread & Live Run Panel (`rsicraft-app`)
- **Non-Blocking Architecture:** Evolutionary campaigns and lab evaluations run on a dedicated worker thread communicating via thread-safe channels, keeping the `egui` UI thread rendering at a solid 60 FPS.
- **Live Run Panel:** Real-time dashboard showing active operator, elapsed seconds, progress bars, per-step score delta markers, and a responsive "Stop after this step" cancellation latch.

---

## 3. Defense-in-Depth Safety Invariants

```
+---------------------------------------------------------------------------------------------------+
|                                  THE 5 PRODUCTION SAFETY INVARIANTS                               |
+---------------------------------------------------------------------------------------------------+
| 1. ZERO-PANIC COMPILATION        | Denies unwrap, expect, panic, todo, and unimplemented at build.|
| 2. AIR-GAPPED CONTAINER SANDBOX  | --network none, --read-only, --cap-drop ALL, unprivileged UID. |
| 3. WALL-CLOCK WATCHDOG REAPER    | 50 ms polling loop terminates runaway processes deterministically.|
| 4. METRIC BOUNDARY INTEGRITY     | Evaluator stdout parsed with strict JSON delimiter validation.  |
| 5. GLYPH ALLOWLIST TOFU GUARD    | Automated GPU rendering checks reject unrenderable characters. |
+---------------------------------------------------------------------------------------------------+
```

1. **Compile-Time Zero-Panic Guarantee:**
   Every workspace crate denies all forms of unhandled panics (`#![deny(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::todo, clippy::unimplemented)]`). All error propagation traverses explicit `Result<T, RsiError>` types.
2. **Air-Gapped Rootless Sandbox:**
   In Docker mode, code execution runs with dropped capabilities, disabled network stacks, read-only root filesystems, and strict memory and PID ceilings.
3. **Host-Side Watchdog:**
   A polling reaper tracks process lifetime on the host side, eliminating child zombies and halting execution when wall-clock deadlines expire.
4. **Metric Boundary Integrity:**
   The evaluation metric `RSI_METRIC_JSON=` is parsed strictly from the final emitted stdout marker, protecting against candidate interference.
5. **GPU Render Safety:**
   `rsicraft-app` tests prevent UI lockups or unrenderable Unicode glyphs across all desktop studio panes.
