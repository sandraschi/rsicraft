use super::*;
use serde_json::json;

fn test_ctx() -> Ctx {
    let reg = Registry::open_in_memory().unwrap();
    Ctx::new(reg, None, None, None)
}

#[test]
fn operator_temperatures_and_code_extraction() {
    assert!((SearchOperator::Draft.target_temperature() - 0.70).abs() < 1e-6);
    assert!((SearchOperator::Improve.target_temperature() - 0.40).abs() < 1e-6);
    assert!((SearchOperator::Debug.target_temperature() - 0.20).abs() < 1e-6);
    assert!((SearchOperator::Crossover.target_temperature() - 0.50).abs() < 1e-6);

    let wrapped = "Here is the code:\n```python\ndef solve(x):\n    return x * 2\n```\nDone.";
    assert_eq!(
        PromptBuilder::extract_code_block(wrapped),
        "def solve(x):\n    return x * 2"
    );

    let thought_wrapped = "<|channel>thought\nLet's try ```python\nbad()\n``` first\n<channel|>```python\ndef solve(x):\n    return x + 1\n```";
    assert_eq!(
        PromptBuilder::extract_code_block(thought_wrapped),
        "def solve(x):\n    return x + 1"
    );
}

#[test]
fn llama_status_failure_keeps_the_code_and_a_short_body() {
    let msg = llm::format_status_failure(
        "http://127.0.0.1:11434/v1/chat/completions",
        500,
        "runner stopped\nafter the budget",
    );
    assert!(msg.contains("status code 500"));
    assert!(msg.contains("runner stopped after the budget"));
    let clipped = llm::format_status_failure("http://example", 500, &"x".repeat(400));
    assert!(clipped.chars().count() < 320);
    assert!(llm::format_status_failure("http://example", 500, "  \n").ends_with("status code 500"));
}

#[test]
fn sandbox_metric_parser_extracts_last_marker() {
    let logs = "Loading data...\nRSI_METRIC_JSON={\"status\":\"SUCCESS\",\"score\":91.25}\n";
    let (status, score) = SandboxRunner::parse_evaluator_output(logs);
    assert_eq!(status, "SUCCESS");
    assert!((score - 91.25).abs() < 1e-6);

    let bad_logs = "Segfault before metric output";
    let (bad_status, bad_score) = SandboxRunner::parse_evaluator_output(bad_logs);
    assert_eq!(bad_status, "METRIC_PARSE_ERROR");
    assert!((bad_score - 0.0).abs() < 1e-6);
}

#[test]
fn demo_seed_campaign_and_lineage_dag() {
    let mut ctx = test_ctx();
    let seed = dispatch(&mut ctx, Command::DemoSeed).unwrap();
    assert_eq!(seed["seeded"], true);
    assert_eq!(seed["cards_created"], 4);

    // Repeating demo_seed on non-empty DB is refused
    assert!(dispatch(&mut ctx, Command::DemoSeed).is_err());

    let frontier = dispatch(
        &mut ctx,
        Command::GetFrontier {
            task_id: "opt-synth".into(),
            limit: 10,
        },
    )
    .unwrap();
    let arr = frontier["frontier"].as_array().unwrap();
    assert_eq!(arr.len(), 4);
    assert!(arr[0]["primary_score"].as_f64().unwrap() >= arr[1]["primary_score"].as_f64().unwrap());

    let lineage = dispatch(
        &mut ctx,
        Command::Lineage {
            task_id: "opt-synth".into(),
        },
    )
    .unwrap();
    assert_eq!(lineage["nodes_count"], 4);
    assert!(lineage["edges_count"].as_u64().unwrap() >= 3);
}

#[test]
fn direct_evaluate_detects_compile_and_runtime_errors() {
    let mut ctx = test_ctx();
    dispatch(
        &mut ctx,
        Command::TaskUpsert {
            task_id: "t1".into(),
            name: "Test".into(),
            description: "Write solve(x)".into(),
            evaluator_script: "print('RSI_METRIC_JSON={\"status\":\"SUCCESS\",\"score\":1.0}')"
                .into(),
        },
    )
    .unwrap();

    let bad = Command::from_tool(
        "rsi_evaluate",
        &json!({
            "task_id": "t1",
            "code": "not valid function",
            "record": false
        }),
    )
    .unwrap();
    let bad_res = dispatch(&mut ctx, bad).unwrap();
    assert_eq!(bad_res["status"], "COMPILE_ERROR");

    let crash = Command::from_tool(
        "rsi_evaluate",
        &json!({
            "task_id": "t1",
            "code": "def solve(x):\n    return 1 / 0",
            "record": true
        }),
    )
    .unwrap();
    let crash_res = dispatch(&mut ctx, crash).unwrap();
    assert_eq!(crash_res["execution_status"], "RUNTIME_ERROR");
}

#[test]
fn multitab_help_supports_all_tabs_and_substring_search() {
    let mut ctx = test_ctx();
    let all = dispatch(
        &mut ctx,
        Command::Help {
            tab: None,
            search: None,
        },
    )
    .unwrap();
    assert_eq!(all["matched_tabs_count"], 10);

    let based_on = dispatch(
        &mut ctx,
        Command::Help {
            tab: Some("based_on".into()),
            search: None,
        },
    )
    .unwrap();
    assert_eq!(based_on["matched_tabs_count"], 1);
    assert_eq!(based_on["tabs"][0]["id"], "based_on");

    let filtered = dispatch(
        &mut ctx,
        Command::Help {
            tab: None,
            search: Some("context_overflow".into()),
        },
    )
    .unwrap();
    assert!(filtered["matched_tabs_count"].as_u64().unwrap() >= 1);

    // The MCP schema enum and the help content must list the same tabs.
    let catalog = crate::tools();
    let help_tool = catalog.iter().find(|t| t["name"] == "rsi_help").unwrap();
    let mut schema_ids: Vec<String> = help_tool["inputSchema"]["properties"]["tab"]["enum"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|v| v.as_str().map(str::to_string))
        .filter(|s| s != "all")
        .collect();
    let mut help_ids = crate::help::tab_ids();
    schema_ids.sort();
    help_ids.sort();
    assert_eq!(schema_ids, help_ids);

    // Every provider failure class has its own troubleshooting entry.
    let trouble = crate::help::all_help_tabs()
        .into_iter()
        .find(|t| t.id == "troubleshoot")
        .unwrap();
    let text: String = trouble
        .sections
        .iter()
        .map(|s| format!("{} {}", s.heading, s.body))
        .collect();
    for kind in crate::llm::LlmFailure::ALL {
        assert!(
            text.contains(kind.as_str()),
            "troubleshoot misses {}",
            kind.as_str()
        );
    }

    // No em dash anywhere in the help text (house style).
    let dump = serde_json::to_string(&crate::help::all_help_tabs()).unwrap();
    assert!(!dump.contains('\u{2014}'));

    let bad = dispatch(
        &mut ctx,
        Command::Help {
            tab: Some("nonexistent".into()),
            search: None,
        },
    );
    assert!(bad.is_err());
}

#[test]
fn unified_diff_and_command_diff() {
    let mut ctx = test_ctx();
    dispatch(&mut ctx, Command::DemoSeed).unwrap();

    let cards_val = dispatch(
        &mut ctx,
        Command::CardList {
            task_id: "opt-synth".into(),
            operator: None,
            status: None,
            limit: 10,
        },
    )
    .unwrap();
    let cards = cards_val["cards"].as_array().unwrap();
    assert!(cards.len() >= 2);
    let c1 = cards[0]["card_id"].as_str().unwrap();
    let c2 = cards[1]["card_id"].as_str().unwrap();

    let diff = dispatch(
        &mut ctx,
        Command::Diff {
            card_a_id: c1.into(),
            card_b_id: c2.into(),
        },
    )
    .unwrap();
    assert_eq!(diff["card_a_id"], c1);
    assert_eq!(diff["card_b_id"], c2);
    let diff_text = diff["diff_text"].as_str().unwrap();
    assert!(diff_text.contains("---"));
    assert!(diff_text.contains("+++"));
}

#[test]
fn hyperparams_get_and_set() {
    let mut ctx = test_ctx();
    let hp = dispatch(&mut ctx, Command::HyperparamsGet).unwrap();
    assert!((hp["lambda_s"].as_f64().unwrap() - 0.50).abs() < 1e-6);

    let updated = dispatch(
        &mut ctx,
        Command::HyperparamsSet {
            w_score: Some(0.60),
            w_delta: Some(0.30),
            w_novelty: Some(0.10),
        },
    )
    .unwrap();
    assert!((updated["lambda_s"].as_f64().unwrap() - 0.60).abs() < 1e-6);
    assert!((updated["lambda_delta"].as_f64().unwrap() - 0.30).abs() < 1e-6);
    assert!((updated["lambda_nu"].as_f64().unwrap() - 0.10).abs() < 1e-6);

    // Negative weights rejected
    let bad = dispatch(
        &mut ctx,
        Command::HyperparamsSet {
            w_score: Some(-0.1),
            w_delta: None,
            w_novelty: None,
        },
    );
    assert!(bad.is_err());
}

#[test]
fn task_export_and_import_and_delete_prune() {
    let mut ctx = test_ctx();
    dispatch(&mut ctx, Command::DemoSeed).unwrap();

    // Export bundle
    let bundle = dispatch(
        &mut ctx,
        Command::Export {
            task_id: "opt-synth".into(),
        },
    )
    .unwrap();
    assert_eq!(bundle["version"], 1);
    assert_eq!(bundle["task"]["task_id"], "opt-synth");
    assert_eq!(bundle["cards"].as_array().unwrap().len(), 4);

    // Prune cards keeping 2
    let prune_res = dispatch(
        &mut ctx,
        Command::CardsPrune {
            task_id: "opt-synth".into(),
            keep_frontier: 2,
        },
    )
    .unwrap();
    assert_eq!(prune_res["cards_remaining"], 2);

    // Delete task
    let del = dispatch(
        &mut ctx,
        Command::TaskDelete {
            task_id: "opt-synth".into(),
        },
    )
    .unwrap();
    assert_eq!(del["deleted"], true);

    let list = dispatch(&mut ctx, Command::TaskList).unwrap();
    assert_eq!(list["count"], 0);

    // Import bundle back
    let imp = dispatch(&mut ctx, Command::Import { bundle }).unwrap();
    assert_eq!(imp["imported_cards"], 4);

    let list2 = dispatch(&mut ctx, Command::TaskList).unwrap();
    assert_eq!(list2["count"], 1);
}

#[test]
fn multi_language_rust_candidate_detection_and_evaluation() {
    assert!(SandboxRunner::is_rust_candidate(
        "pub fn solve(x: i32) -> i32 { x * 2 }",
        "extern crate candidate; fn main() {}"
    ));
    assert!(!SandboxRunner::is_rust_candidate(
        "def solve(x):\n    return x * 2",
        "import json, candidate"
    ));

    // Demo evaluation on Rust candidate
    let res = SandboxRunner::run_demo_evaluation(
        "pub fn solve(x: i32) -> i32 { x * 2 }",
        SearchOperator::Draft,
        None,
        1,
    );
    assert_eq!(res.status, "SUCCESS");
    assert!(res.primary_score > 70.0);

    // Demo panic detection
    let panic_res = SandboxRunner::run_demo_evaluation(
        "pub fn solve() { panic!(\"boom\"); }",
        SearchOperator::Draft,
        None,
        1,
    );
    assert_eq!(panic_res.status, "RUNTIME_ERROR");
}

#[test]
fn code_extraction_handles_rust_untagged_and_truncated_fences() {
    // The fence info string must never leak into the candidate source.
    let rust = "Sure:\n```rust\npub fn solve(x: i32) -> i32 { x * 2 }\n```";
    assert_eq!(
        PromptBuilder::extract_code_block(rust),
        "pub fn solve(x: i32) -> i32 { x * 2 }"
    );

    let untagged = "```\ndef solve(x):\n    return x\n```";
    assert_eq!(
        PromptBuilder::extract_code_block(untagged),
        "def solve(x):\n    return x"
    );

    // A tagged code block wins over an earlier non-code block.
    let mixed = "```text\nplan: double it\n```\n```python\ndef solve(x):\n    return x * 2\n```";
    assert_eq!(
        PromptBuilder::extract_code_block(mixed),
        "def solve(x):\n    return x * 2"
    );

    // Reply cut off at the token limit: no closing fence.
    let truncated = "```python\ndef solve(x):\n    return x";
    assert_eq!(
        PromptBuilder::extract_code_block(truncated),
        "def solve(x):\n    return x"
    );

    // A fence nested in a markdown list is indented as a whole.
    let nested = "1. Draft:\n    ```python\n    import math\n\n    def solve(x):\n        return x\n    ```\n";
    assert_eq!(
        PromptBuilder::extract_code_block(nested),
        "import math\n\ndef solve(x):\n    return x"
    );

    let bare = "def solve(x):\n    return x";
    assert_eq!(PromptBuilder::extract_code_block(bare), bare);
}

#[test]
fn prompts_follow_the_task_language() {
    let rust_eval = "extern crate candidate;\nfn main() { println!(\"{}\", candidate::solve(2)); }";
    assert_eq!(
        CodeLanguage::from_evaluator(rust_eval),
        Some(CodeLanguage::Rust)
    );
    assert_eq!(
        CodeLanguage::from_evaluator("import json, candidate"),
        Some(CodeLanguage::Python)
    );
    assert_eq!(CodeLanguage::from_evaluator("  "), None);

    let sys = PromptBuilder::build_system_prompt(SearchOperator::Draft, CodeLanguage::Rust);
    assert!(sys.contains("tagged rust"));
    assert!(
        !sys.contains("```"),
        "a literal fence in the prompt gets echoed back as fake code"
    );
    assert!(sys.contains("`pub`"));
    assert!(!sys.contains("Python"));
    assert!(!sys.contains("%LANG%"));

    let user = PromptBuilder::build_user_prompt(
        SearchOperator::Improve,
        CodeLanguage::Python,
        "spec",
        Some("def solve(): pass"),
        None,
        None,
        None,
    );
    assert!(user.contains("```python\ndef solve(): pass"));

    // A Python candidate that merely mentions `fn ` is still Python when the
    // evaluator is Python.
    assert!(!SandboxRunner::is_rust_candidate(
        "x = 'pub fn solve'",
        "import json, candidate"
    ));
}

#[test]
fn search_prompts_aim_at_the_task_score_and_show_parent_results() {
    // Regression (2026-12-01): IMPROVE was told to "increase execution speed"
    // and neither IMPROVE nor CROSSOVER saw what its parents had scored. On the
    // quality-scored pack-v2 tasks the children ran in 0.2 s of a 3 s allowance
    // and never beat the first draft (amplification 1.00).
    for op in [
        SearchOperator::Draft,
        SearchOperator::Improve,
        SearchOperator::Crossover,
    ] {
        let sys = PromptBuilder::build_system_prompt(op, CodeLanguage::Python).to_ascii_lowercase();
        assert!(!sys.contains("speed"), "{op} must not assume a speed task");
        assert!(
            !sys.contains("high-performance"),
            "{op} must not assume a speed task"
        );
        assert!(
            sys.contains("score"),
            "{op} must name the task score as the goal"
        );
    }

    let feedback = PromptBuilder::parent_feedback("SUCCESS", 39.36, "cut 512 of 700 edges");
    assert!(feedback.contains("SUCCESS"));
    assert!(feedback.contains("39.36"));
    assert!(feedback.contains("cut 512 of 700 edges"));

    let improve = PromptBuilder::build_user_prompt(
        SearchOperator::Improve,
        CodeLanguage::Python,
        "spec",
        Some("def solve(): pass"),
        None,
        Some(&feedback),
        None,
    );
    assert!(improve.contains("39.36"));

    let cross = PromptBuilder::build_user_prompt(
        SearchOperator::Crossover,
        CodeLanguage::Python,
        "spec",
        Some("def solve(): return 1"),
        Some("def solve(): return 2"),
        Some("result of parent a"),
        Some("result of parent b"),
    );
    assert!(cross.contains("result of parent a"));
    assert!(cross.contains("result of parent b"));
}

#[test]
fn newest_uv_python_is_chosen_by_version_number() {
    // Regression (2026-12-01): the directory names were sorted as text, so
    // cpython-3.8.20 beat cpython-3.13.5 and candidates ran on Python 3.8.
    let mut names = [
        "cpython-3.8.20-windows-x86_64-none",
        "cpython-3.13.5-windows-x86_64-none",
        "cpython-3.10.19-windows-x86_64-none",
        "cpython-3.12.9-windows-x86_64-none",
    ];
    names.sort_by_key(|n| SandboxRunner::cpython_version(n));
    assert_eq!(
        names.last().copied(),
        Some("cpython-3.13.5-windows-x86_64-none")
    );
    assert_eq!(
        SandboxRunner::cpython_version("cpython-3.13.5-x"),
        (3, 13, 5)
    );
    assert_eq!(SandboxRunner::cpython_version("something-else"), (0, 0, 0));
}

#[test]
fn metric_parser_normalizes_unknown_status_and_log_tail_is_char_safe() {
    let (status, score) =
        SandboxRunner::parse_evaluator_output("RSI_METRIC_JSON={\"status\":\"OK\",\"score\":9.0}");
    assert_eq!(status, "METRIC_PARSE_ERROR");
    assert!(score.abs() < 1e-9);

    let (status, score) = SandboxRunner::parse_evaluator_output(
        "RSI_METRIC_JSON={\"status\":\"RUNTIME_ERROR\",\"score\":0.0}",
    );
    assert_eq!(status, "RUNTIME_ERROR");
    assert!(score.abs() < 1e-9);

    assert_eq!(sandbox::tail_str("abcdef", 3), "def");
    assert_eq!(sandbox::tail_str("ab", 3), "ab");
    // Never split a multi-byte character.
    assert_eq!(sandbox::tail_str("a\u{00e9}b", 2), "b");
}

#[test]
fn operators_refuse_to_run_without_the_parents_they_need() {
    let mut ctx = test_ctx();
    dispatch(
        &mut ctx,
        Command::TaskUpsert {
            task_id: "t".into(),
            name: "T".into(),
            description: "Write solve(x)".into(),
            evaluator_script: "import candidate".into(),
        },
    )
    .unwrap();
    let step = |op| Command::Step {
        task_id: "t".into(),
        operator: op,
        provider: "demo".into(),
        sandbox_mode: "demo".into(),
        timeout_secs: 5,
    };

    assert!(dispatch(&mut ctx, step(SearchOperator::Improve)).is_err());
    assert!(dispatch(&mut ctx, step(SearchOperator::Crossover)).is_err());

    dispatch(&mut ctx, step(SearchOperator::Draft)).unwrap();
    // One card: CROSSOVER must not pair it with itself.
    assert!(dispatch(&mut ctx, step(SearchOperator::Crossover)).is_err());

    dispatch(&mut ctx, step(SearchOperator::Improve)).unwrap();
    let cross = dispatch(&mut ctx, step(SearchOperator::Crossover)).unwrap();
    assert_ne!(cross["parent_a_id"], cross["parent_b_id"]);
    assert!(cross["parent_a_id"].is_string() && cross["parent_b_id"].is_string());
}

#[test]
fn campaign_adapts_schedule_and_never_debugs_working_code() {
    let mut ctx = test_ctx();
    dispatch(
        &mut ctx,
        Command::TaskUpsert {
            task_id: "t".into(),
            name: "T".into(),
            description: "Write solve(x)".into(),
            evaluator_script: "import candidate".into(),
        },
    )
    .unwrap();
    let res = dispatch(
        &mut ctx,
        Command::Campaign {
            task_id: "t".into(),
            steps: 8,
            provider: "demo".into(),
            sandbox_mode: "demo".into(),
            timeout_secs: 5,
        },
    )
    .unwrap();
    assert_eq!(res["steps_executed"], 8);
    assert_eq!(res["aborted"], false);
    let steps = res["steps"].as_array().unwrap();
    assert_eq!(steps[0]["operator"], "DRAFT");
    // The demo oracle never fails, so there is never a faulty card to DEBUG.
    assert!(steps.iter().all(|s| s["operator"] != "DEBUG"));
    for s in steps.iter().filter(|s| s["operator"] == "CROSSOVER") {
        assert_ne!(s["parent_a_id"], s["parent_b_id"]);
    }
}

#[test]
fn hyperparams_survive_a_restart() {
    let dir = std::env::temp_dir().join(format!("rsicraft-test-{}", uuid::Uuid::new_v4()));
    let db = dir.join("hp.db");
    {
        let mut ctx = Ctx::new(Registry::open(&db).unwrap(), None, None, None);
        dispatch(
            &mut ctx,
            Command::HyperparamsSet {
                w_score: Some(0.2),
                w_delta: Some(0.3),
                w_novelty: Some(0.5),
            },
        )
        .unwrap();
    }
    {
        let mut ctx = Ctx::new(Registry::open(&db).unwrap(), None, None, None);
        let hp = dispatch(&mut ctx, Command::HyperparamsGet).unwrap();
        assert!((hp["lambda_s"].as_f64().unwrap() - 0.2).abs() < 1e-9);
        assert!((hp["lambda_nu"].as_f64().unwrap() - 0.5).abs() < 1e-9);
    }
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn diff_trims_common_context_and_stays_correct() {
    let a = "def solve(arr):\n    best = 0\n    for x in arr:\n        best = max(best, x)\n    return best";
    let b = "def solve(arr):\n    best = 0\n    for x in arr:\n        if x > best:\n            best = x\n    return best";
    let (text, added, removed) = generate_unified_diff("a.py", a, "b.py", b);
    assert_eq!((added, removed), (2, 1));
    assert!(text.contains(" def solve(arr):\n"));
    assert!(text.contains("-        best = max(best, x)\n"));
    assert!(text.contains("+        if x > best:\n+            best = x\n"));
    assert!(text.ends_with("     return best\n"));

    // Pure append and pure prefix removal.
    let (_, added, removed) = generate_unified_diff("a", "x\ny", "b", "x\ny\nz");
    assert_eq!((added, removed), (1, 0));
    let (_, added, removed) = generate_unified_diff("a", "w\nx\ny", "b", "x\ny");
    assert_eq!((added, removed), (0, 1));
}

#[test]
fn dataset_bandit_and_honest_training_gate() {
    let mut ctx = test_ctx();
    dispatch(&mut ctx, Command::DemoSeed).unwrap();

    // Rung 2: Self-Evolution Trace Curation
    let dataset = dispatch(
        &mut ctx,
        Command::DatasetExport {
            task_id: "opt-synth".into(),
            format: "all".into(),
            min_delta: 0.0,
        },
    )
    .unwrap();
    let sft = dataset["sft_traces"].as_array().unwrap();
    assert!(!sft.is_empty(), "expected SFT traces from demo seed cards");
    assert!(dataset["summary"]["sft_traces_count"].as_u64().unwrap() >= 1);

    // Rung 3: Meta-Evolution Multi-Armed Bandit
    let bandit = dispatch(
        &mut ctx,
        Command::BanditStatus {
            task_id: "opt-synth".into(),
        },
    )
    .unwrap();
    let arms = bandit["arms"].as_array().unwrap();
    assert_eq!(
        arms.len(),
        4,
        "expected 4 operator arms (DRAFT, IMPROVE, DEBUG, CROSSOVER)"
    );
    assert!(bandit["recommended_operator"].as_str().is_some());

    // Training: a dry run reports the dataset and changes nothing.
    let train = dispatch(
        &mut ctx,
        Command::TrainStep {
            task_id: "opt-synth".into(),
            epochs: 3,
            learning_rate: 0.0002,
            dry_run: true,
        },
    )
    .unwrap();
    assert_eq!(train["trained"], false);
    assert!(train["sft_samples"].as_u64().unwrap() >= 1);
    assert!(train["adapter_path"].is_null());
    let task = ctx.reg.get_task("opt-synth").unwrap().unwrap();
    assert_eq!(
        task.active_model_gen, 0,
        "a dry run must not advance the generation"
    );

    // Promotion gate: refuses to "compare" models on the demo oracle, and
    // refuses to run without an explicit candidate. No fake promotions.
    let gate = |sandbox: &str, candidate: Option<&str>| Command::PromoteGate {
        task_id: "opt-synth".into(),
        trials: 3,
        steps: 2,
        sandbox_mode: sandbox.into(),
        timeout_secs: 5,
        baseline_alias: None,
        candidate_alias: candidate.map(str::to_string),
    };
    assert!(dispatch(&mut ctx, gate("demo", Some("frontis-g1"))).is_err());
    assert!(dispatch(&mut ctx, gate("local", None)).is_err());
    let task = ctx.reg.get_task("opt-synth").unwrap().unwrap();
    assert_eq!(task.active_model_gen, 0);
}

#[test]
fn welch_statistic_separates_clear_wins_from_noise() {
    assert!(welch_t(&[1.0, 1.1, 0.9], &[2.0, 2.1, 1.9]) > GATE_T_THRESHOLD);
    assert!(welch_t(&[1.0, 1.4, 0.6], &[1.1, 0.7, 1.3]).abs() < GATE_T_THRESHOLD);
    assert!(welch_t(&[2.0, 2.1, 1.9], &[1.0, 1.1, 0.9]) < 0.0);
    assert!(welch_t(&[1.0, 1.0, 1.0], &[1.0, 1.0, 1.0]).abs() < 1e-12);
}

#[test]
fn step_phases_compose_to_the_same_result_as_dispatch() {
    let mut ctx = test_ctx();
    dispatch(&mut ctx, Command::DemoSeed).unwrap();
    // plan (store read) -> run (no store, movable to a worker thread) -> commit.
    let plan = plan_step(
        &ctx,
        "opt-synth",
        SearchOperator::Improve,
        "demo",
        "demo",
        5,
    )
    .unwrap();
    assert!(plan.parent_a_id.is_some());
    let (llm, sandbox) = (
        ctx.llm.clone(),
        SandboxRunner::new(ctx.sandbox.image_tag.clone()),
    );
    let outcome = std::thread::spawn(move || run_step(&plan, &llm, &sandbox).map(|o| (plan, o)))
        .join()
        .unwrap()
        .unwrap();
    let card = commit_step(&ctx, &outcome.0, &outcome.1).unwrap();
    assert_eq!(card["operator"], "IMPROVE");
    assert_eq!(ctx.reg.status().unwrap().cards_count, 5);
    assert!(plan_step(&ctx, "opt-synth", SearchOperator::Draft, "bogus", "demo", 5).is_err());
    assert!(plan_step(&ctx, "opt-synth", SearchOperator::Draft, "demo", "bogus", 5).is_err());
}

#[test]
fn promote_gate_trials_clamp_matches_the_schema() {
    let low = Command::from_tool("rsi_promote_gate", &json!({"trials": 1, "steps": 0}));
    let high = Command::from_tool("rsi_promote_gate", &json!({"trials": 100, "steps": 1000}));
    assert!(matches!(
        low,
        Ok(Command::PromoteGate {
            trials: 3,
            steps: 1,
            timeout_secs: 30,
            ref sandbox_mode,
            ..
        }) if sandbox_mode == "local"
    ));
    assert!(matches!(
        high,
        Ok(Command::PromoteGate {
            trials: 20,
            steps: 64,
            ..
        })
    ));
}

#[test]
fn help_api_tab_does_not_claim_a_finished_ladder() {
    let help = help::query_help(Some("api"), None).ok();
    let text = help.map(|v| v.to_string()).unwrap_or_default();
    assert!(text.contains("campaigns do not use it"), "{text}");
    assert!(text.contains("does not change the active model"), "{text}");
    assert!(!text.contains("Thompson"), "{text}");
    assert!(!text.contains("advancing active model"), "{text}");
}

#[allow(clippy::too_many_arguments)]
fn search_card(
    ctx: &Ctx,
    id: &str,
    parent: Option<&str>,
    operator: &str,
    status: &str,
    score: f64,
    code: &str,
    log: &str,
) {
    ctx.reg
        .record_experience_card(
            &NewCardInput {
                card_id: id,
                task_id: "t",
                parent_a_id: parent,
                parent_b_id: None,
                operator_used: operator,
                code,
                execution_status: status,
                raw_output: log,
                primary_score: score,
                score_std: 0.0,
                runs_count: 1,
                model_generation: 0,
                execution_time_ms: 1,
            },
            &ctx.hyperparams,
        )
        .unwrap();
}

fn search_ctx() -> Ctx {
    let ctx = test_ctx();
    ctx.reg
        .upsert_task("t", "T", "Write solve().", "import candidate")
        .unwrap();
    ctx
}

#[test]
fn experience_memory_tells_the_model_what_was_tried() {
    // The reference harness shows each operator the attempts around its parent.
    // rsicraft stored those cards and never showed them (audit of 2026-12-01).
    assert_eq!(
        PromptBuilder::approach_note("# approach: greedy by degree\ndef solve():\n    pass\n")
            .as_deref(),
        Some("greedy by degree")
    );
    assert_eq!(
        PromptBuilder::approach_note("// Approach: sort first\npub fn solve() {}\n").as_deref(),
        Some("sort first")
    );
    assert_eq!(
        PromptBuilder::approach_note("def solve():\n    pass\n"),
        None
    );
    assert_eq!(
        PromptBuilder::failure_signature(
            "Traceback (most recent call last):\n  File \"candidate.py\", line 3\nIndexError: list index out of range\nRSI_METRIC_JSON={\"status\": \"RUNTIME_ERROR\", \"score\": 0.0}\n"
        )
        .as_deref(),
        Some("IndexError: list index out of range")
    );
    assert_eq!(PromptBuilder::experience_memory(&[]), None);

    let ctx = search_ctx();
    search_card(
        &ctx,
        "d1",
        None,
        "DRAFT",
        "SUCCESS",
        10.0,
        "# approach: greedy by degree\ndef solve():\n    return 1\n",
        "",
    );
    search_card(
        &ctx,
        "i1",
        Some("d1"),
        "IMPROVE",
        "SUCCESS",
        12.0,
        "# approach: add 2-opt local search\ndef solve():\n    return 2\n",
        "",
    );
    search_card(
        &ctx,
        "i2",
        Some("d1"),
        "IMPROVE",
        "RUNTIME_ERROR",
        0.0,
        "def solve():\n    return 3\n",
        "IndexError: list index out of range\n",
    );

    let d1 = ctx.reg.get_card("d1").unwrap().unwrap();
    let improving_d1 =
        experience_entries(&ctx, "t", SearchOperator::Improve, Some(&d1), None).unwrap();
    let notes: Vec<&str> = improving_d1.iter().map(|e| e.note.as_str()).collect();
    assert!(notes.contains(&"add 2-opt local search"));
    assert!(notes.contains(&"IndexError: list index out of range"));
    assert!(
        !notes.contains(&"greedy by degree"),
        "the parent is in the prompt already"
    );

    let i1 = ctx.reg.get_card("i1").unwrap().unwrap();
    let improving_i1 =
        experience_entries(&ctx, "t", SearchOperator::Improve, Some(&i1), None).unwrap();
    assert_eq!(improving_i1.len(), 1);
    assert_eq!(improving_i1[0].relation, "ancestor of this parent");
    assert_eq!(improving_i1[0].note, "greedy by degree");

    // A fresh draft is told which drafts exist, and every prompt asks for the
    // approach line the memory is built from.
    let with_memory = SearchOptions {
        adaptive_schedule: false,
        memory: true,
    };
    let plan = plan_step_with(
        &ctx,
        "t",
        SearchOperator::Draft,
        "demo",
        "demo",
        5,
        with_memory,
    )
    .unwrap();
    assert!(plan.user_prompt.contains("WHAT HAS BEEN TRIED"));
    assert!(plan.user_prompt.contains("greedy by degree"));
    assert!(plan.system_prompt.contains("approach:"));

    // Memory is opt-in: the plain search sends neither the list nor the
    // request for an approach line (measured 2026-12-01, no gain from either).
    let plain = plan_step_with(
        &ctx,
        "t",
        SearchOperator::Draft,
        "demo",
        "demo",
        5,
        SearchOptions::default(),
    )
    .unwrap();
    assert!(!plain.user_prompt.contains("WHAT HAS BEEN TRIED"));
    assert!(!plain.system_prompt.contains("approach:"));
}

#[test]
fn campaign_schedule_follows_the_state_of_the_search() {
    assert_eq!(refinement_operator(0.05, 5), SearchOperator::Draft);
    assert_eq!(refinement_operator(0.30, 5), SearchOperator::Crossover);
    assert_eq!(refinement_operator(0.90, 5), SearchOperator::Improve);
    assert_eq!(refinement_operator(0.30, 1), SearchOperator::Improve);
    assert_eq!(refinement_operator(0.90, 0), SearchOperator::Draft);

    let ctx = search_ctx();
    assert_eq!(
        adaptive_operator(&ctx, "t", 0).unwrap(),
        SearchOperator::Draft
    );

    // Both parts of the search are off unless asked for.
    assert_eq!(
        SearchOptions::from_values(None, None),
        SearchOptions::default()
    );
    assert!(!SearchOptions::default().adaptive_schedule && !SearchOptions::default().memory);
    assert!(SearchOptions::from_values(Some(" Adaptive "), None).adaptive_schedule);
    assert!(!SearchOptions::from_values(Some("cycle"), Some("off")).adaptive_schedule);
    assert!(SearchOptions::from_values(None, Some("on")).memory);
    assert!(!SearchOptions::from_values(None, Some("off")).memory);
    let adaptive = SearchOptions {
        adaptive_schedule: true,
        memory: false,
    };

    // One working draft is not enough to start refining.
    // (The fixed cycle would already improve it at step 1.)
    search_card(
        &ctx,
        "d1",
        None,
        "DRAFT",
        "SUCCESS",
        10.0,
        "def solve():\n    return 1\n",
        "",
    );
    assert_eq!(
        adaptive_operator(&ctx, "t", 1).unwrap(),
        SearchOperator::Draft
    );

    // A card that just failed is repaired next, and DEBUG targets that card.
    search_card(
        &ctx,
        "d2",
        None,
        "DRAFT",
        "RUNTIME_ERROR",
        0.0,
        "def solve():\n    return 2\n",
        "NameError: name 'x' is not defined\n",
    );
    assert_eq!(
        adaptive_operator(&ctx, "t", 2).unwrap(),
        SearchOperator::Debug
    );
    let plan = plan_step_with(
        &ctx,
        "t",
        SearchOperator::Debug,
        "demo",
        "demo",
        5,
        adaptive,
    )
    .unwrap();
    assert_eq!(plan.parent_a_id.as_deref(), Some("d2"));

    // Three failed repairs in a row end the chain.
    let mut parent = "d2".to_string();
    for n in 1..=MAX_DEBUG_DEPTH {
        let id = format!("g{n}");
        search_card(
            &ctx,
            &id,
            Some(&parent),
            "DEBUG",
            "RUNTIME_ERROR",
            0.0,
            &format!("def solve():\n    return {}\n", 10 + n),
            "NameError: name 'x' is not defined\n",
        );
        parent = id;
        let next = adaptive_operator(&ctx, "t", 3).unwrap();
        if n < MAX_DEBUG_DEPTH {
            assert_eq!(next, SearchOperator::Debug, "repair {n} failed, try again");
        } else {
            assert_ne!(next, SearchOperator::Debug, "the chain must end");
        }
    }
}

/// Evaluator whose score depends on the instance set: the candidate is asked
/// for `solve(offset)`, so a candidate can be good on the search's instances
/// (offset 0) and bad on unseen ones.
const OFFSET_EVALUATOR: &str = "import json\nimport os\n\nimport candidate\n\nOFFSET = int(os.environ.get(\"RSI_SEED_OFFSET\", \"0\"))\nprint(\"RSI_METRIC_JSON=\" + json.dumps({\"status\": \"SUCCESS\", \"score\": float(candidate.solve(OFFSET))}))\n";

fn record_local(ctx: &mut Ctx, task_id: &str, code: &str) {
    dispatch(
        ctx,
        Command::Evaluate {
            task_id: task_id.into(),
            code: code.into(),
            operator: SearchOperator::Draft,
            parent_a_id: None,
            parent_b_id: None,
            sandbox_mode: "local".into(),
            timeout_secs: 30,
            record: true,
        },
    )
    .unwrap();
}

#[test]
fn holdout_check_tells_a_real_gain_from_a_fitted_one() {
    let mut ctx = test_ctx();
    let holdout = |ctx: &mut Ctx, task: &str| {
        dispatch(
            ctx,
            Command::Holdout {
                task_id: task.into(),
                seed_offset: 1000,
                sandbox_mode: "local".into(),
                timeout_secs: 30,
            },
        )
        .unwrap()
    };

    // The best card of the search is only good on the search's own instances.
    ctx.reg
        .upsert_task("fitted", "Fitted", "Write solve(offset).", OFFSET_EVALUATOR)
        .unwrap();
    record_local(&mut ctx, "fitted", "def solve(offset):\n    return 5.0\n");
    record_local(
        &mut ctx,
        "fitted",
        "def solve(offset):\n    return 9.0 if offset == 0 else 2.0\n",
    );
    let fitted = holdout(&mut ctx, "fitted");
    assert_eq!(fitted["verdict"], "not_improved", "{fitted}");
    assert_eq!(fitted["baseline"]["score_in_search"], 5.0);
    assert_eq!(fitted["best"]["score_in_search"], 9.0);
    assert_eq!(fitted["best"]["score_held_out"], 2.0);

    // A gain that carries over.
    ctx.reg
        .upsert_task("real", "Real", "Write solve(offset).", OFFSET_EVALUATOR)
        .unwrap();
    record_local(&mut ctx, "real", "def solve(offset):\n    return 5.0\n");
    record_local(&mut ctx, "real", "def solve(offset):\n    return 8.0\n");
    let real = holdout(&mut ctx, "real");
    assert_eq!(real["verdict"], "improved", "{real}");
    assert_eq!(real["gain_held_out"], 3.0);

    // Nothing better than the baseline was found.
    ctx.reg
        .upsert_task("flat", "Flat", "Write solve(offset).", OFFSET_EVALUATOR)
        .unwrap();
    record_local(&mut ctx, "flat", "def solve(offset):\n    return 5.0\n");
    assert_eq!(holdout(&mut ctx, "flat")["verdict"], "no_better_card");

    // An evaluator that ignores the offset would be scored on the same
    // instances again: the check says so and runs nothing.
    ctx.reg
        .upsert_task(
            "blind",
            "Blind",
            "Write solve().",
            "import candidate\nprint('RSI_METRIC_JSON={\"status\": \"SUCCESS\", \"score\": 1.0}')\n",
        )
        .unwrap();
    assert_eq!(holdout(&mut ctx, "blind")["verdict"], "not_supported");

    // Offset 0 is the search's own setting.
    assert!(dispatch(
        &mut ctx,
        Command::Holdout {
            task_id: "real".into(),
            seed_offset: 0,
            sandbox_mode: "local".into(),
            timeout_secs: 30,
        },
    )
    .is_err());
}

#[test]
fn optimize_records_the_baseline_searches_and_reports() {
    let mut ctx = test_ctx();
    let run = |ctx: &mut Ctx, code: &str| {
        dispatch(
            ctx,
            Command::Optimize {
                task_id: "mine".into(),
                name: None,
                description: "Write solve(offset) returning a large number.".into(),
                evaluator_script: OFFSET_EVALUATOR.into(),
                code: code.into(),
                steps: 3,
                provider: "demo".into(),
                sandbox_mode: "demo".into(),
                timeout_secs: 30,
                seed_offset: 1000,
            },
        )
    };
    assert!(
        run(&mut ctx, "x = 1\n").is_err(),
        "a baseline without a function is refused before anything is stored"
    );
    assert!(ctx.reg.get_task("mine").unwrap().is_none());

    let out = run(&mut ctx, "def solve(offset):\n    return 5.0\n").unwrap();
    assert_eq!(out["task_id"], "mine");
    assert!(out["baseline"]["card_id"].is_string());
    assert_eq!(out["campaign"]["steps_executed"], 3);
    assert!(out["best_code"].as_str().is_some_and(|c| !c.is_empty()));
    // The demo sandbox invents scores, so no held-out claim is made.
    assert_eq!(out["holdout"]["verdict"], "not_supported");

    assert!(
        run(&mut ctx, "def solve(offset):\n    return 6.0\n").is_err(),
        "a task that already has cards is not overwritten"
    );
}
