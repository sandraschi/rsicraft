//! Evolutionary operators and prompt synthesis for RSICraft.
//!
//! Implements the 4-operator action space (`DRAFT`, `IMPROVE`, `DEBUG`, `CROSSOVER`)
//! with operator-specific sampling temperatures and prompt construction.

use serde::{Deserialize, Serialize};
use std::fmt;
use std::fmt::Write as _;

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
pub enum SearchOperator {
    Draft,
    Improve,
    Debug,
    Crossover,
}

impl SearchOperator {
    pub fn parse(raw: &str) -> Result<Self, String> {
        match raw.trim().to_ascii_uppercase().as_str() {
            "DRAFT" => Ok(Self::Draft),
            "IMPROVE" => Ok(Self::Improve),
            "DEBUG" => Ok(Self::Debug),
            "CROSSOVER" => Ok(Self::Crossover),
            other => Err(format!(
                "invalid operator '{other}'; expected DRAFT, IMPROVE, DEBUG, or CROSSOVER"
            )),
        }
    }

    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Draft => "DRAFT",
            Self::Improve => "IMPROVE",
            Self::Debug => "DEBUG",
            Self::Crossover => "CROSSOVER",
        }
    }

    /// Target sampling temperature per the Frontis-MA1 / OpenRSI specification.
    #[must_use]
    pub const fn target_temperature(self) -> f64 {
        match self {
            Self::Draft => 0.70,
            Self::Improve => 0.40,
            Self::Debug => 0.20,
            Self::Crossover => 0.50,
        }
    }
}

impl fmt::Display for SearchOperator {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

/// Language a task's candidates are written in. The evaluator script defines
/// the task, so it is the source of truth for the language.
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
pub enum CodeLanguage {
    Python,
    Rust,
}

impl CodeLanguage {
    /// Detect the language from an evaluator script. `None` when the script is blank.
    #[must_use]
    pub fn from_evaluator(evaluator_script: &str) -> Option<Self> {
        if evaluator_script.trim().is_empty() {
            return None;
        }
        let rust = evaluator_script.contains("extern crate candidate")
            || evaluator_script.contains("fn main")
            || evaluator_script.contains("candidate::");
        Some(if rust { Self::Rust } else { Self::Python })
    }

    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::Python => "Python",
            Self::Rust => "Rust",
        }
    }

    /// Info string used on markdown code fences.
    #[must_use]
    pub const fn fence(self) -> &'static str {
        match self {
            Self::Python => "python",
            Self::Rust => "rust",
        }
    }

    /// Line comment marker of the language.
    #[must_use]
    pub const fn comment(self) -> &'static str {
        match self {
            Self::Python => "#",
            Self::Rust => "//",
        }
    }

    const fn contract(self) -> &'static str {
        match self {
            Self::Python => "",
            Self::Rust => " The code is compiled as a library crate named `candidate` using only the Rust standard library, so every item the task asks for must be `pub`.",
        }
    }
}

/// One earlier attempt of the same search, as shown to the model.
///
/// This is the experience memory of the reference harness in small: the model
/// sees what was tried around the parent it is given, what each attempt scored
/// and why a failed one failed, so it does not walk into the same wall twice.
#[derive(Debug, Clone, PartialEq)]
pub struct MemoryEntry {
    /// How the attempt relates to the step at hand, for example `ancestor`.
    pub relation: &'static str,
    pub operator: String,
    pub status: String,
    pub score: f64,
    /// Score change against its own parent (0 for a draft).
    pub delta: f64,
    /// The attempt's own approach line, or its failure signature.
    pub note: String,
}

/// Longest approach note or failure signature quoted in a prompt.
const MAX_NOTE_CHARS: usize = 200;

/// Fence info strings that mark a block as candidate source code.
const CODE_TAGS: &[&str] = &["python", "py", "python3", "rust", "rs"];

pub struct PromptBuilder;

impl PromptBuilder {
    #[must_use]
    pub fn build_system_prompt(op: SearchOperator, lang: CodeLanguage) -> String {
        let role = match op {
            SearchOperator::Draft => {
                "You are an expert autonomous algorithm architect. Your task is to draft a clean, correct %LANG% candidate solution that reaches the highest score the task specification allows. The specification says how the score is computed and which limits apply; use what the limits allow."
            }
            SearchOperator::Improve => {
                "You are an expert at improving working programs. The provided %LANG% solution runs and has a measured score. Change it so that it reaches a higher score on the task's own metric, exactly as the task specification defines that score. Read the parent result to see where the score is lost, keep the solution correct, and stay inside every limit the task states."
            }
            SearchOperator::Debug => {
                "You are a master debugging engineer. Analyze the provided %LANG% code and its corresponding sandbox failure log or stack trace. Fix all defects and runtime crashes."
            }
            SearchOperator::Crossover => {
                "You are an evolutionary code synthesis engine. Analyze two parent %LANG% solutions targeting the same problem. Each parent comes with its measured result. Recombine the stronger structural, algorithmic, and data-structure design elements of both into one solution that reaches a higher score on the task's own metric than either parent."
            }
        };
        format!(
            "{}{} Answer with the complete {} program only, as a single fenced code block tagged {}. Put nothing outside the block.",
            role.replace("%LANG%", lang.name()),
            lang.contract(),
            lang.name(),
            lang.fence()
        )
    }

    /// Sentence added to the system prompt when experience memory is on: it
    /// asks for the `approach:` comment the memory is built from.
    #[must_use]
    pub fn approach_instruction(lang: CodeLanguage) -> String {
        format!(
            " Make the first line of the program a comment of the form `{} approach: ...` that says in one sentence what this version does and what it changes.",
            lang.comment()
        )
    }

    /// The `approach:` comment a candidate carries near its top, without the
    /// comment marker. `None` when the model did not write one.
    #[must_use]
    pub fn approach_note(code: &str) -> Option<String> {
        code.lines().take(8).find_map(|line| {
            let text = line.trim().trim_start_matches(['#', '/']).trim_start();
            let head = text.get(..9)?;
            if !head.eq_ignore_ascii_case("approach:") {
                return None;
            }
            let note = text.get(9..)?.trim();
            (!note.is_empty()).then(|| note.chars().take(MAX_NOTE_CHARS).collect())
        })
    }

    /// The line of an evaluator log that says why a candidate failed: the last
    /// line naming an error, a timeout or an invalid result, else the last
    /// line that is not the metric line.
    #[must_use]
    pub fn failure_signature(raw_output: &str) -> Option<String> {
        let lines: Vec<&str> = raw_output
            .lines()
            .map(str::trim)
            .filter(|l| !l.is_empty() && !l.starts_with("RSI_METRIC_JSON"))
            .collect();
        let telling = lines.iter().rev().find(|l| {
            let lower = l.to_ascii_lowercase();
            [
                "error",
                "exception",
                "invalid",
                "timed out",
                "timeout",
                "scored 0",
                "limit",
            ]
            .iter()
            .any(|needle| lower.contains(needle))
        });
        telling
            .or_else(|| lines.last())
            .map(|l| l.chars().take(MAX_NOTE_CHARS).collect())
    }

    /// The experience memory section appended to a user prompt, or `None`
    /// when there is nothing to show.
    #[must_use]
    pub fn experience_memory(entries: &[MemoryEntry]) -> Option<String> {
        if entries.is_empty() {
            return None;
        }
        let mut out = String::from(
            "### WHAT HAS BEEN TRIED IN THIS SEARCH\nEach line is an earlier attempt: its relation to this step, operator, status, score, score change against its own parent, and its approach or the reason it failed.\n",
        );
        for e in entries {
            let note = if e.note.is_empty() {
                "no note"
            } else {
                e.note.as_str()
            };
            // Writing to a String cannot fail.
            let _ = writeln!(
                out,
                "- {}: {} {} score {:.2} (change {:+.2}): {}",
                e.relation, e.operator, e.status, e.score, e.delta, note
            );
        }
        out.push_str(
            "Do not repeat an approach that failed or lowered the score. Build on what raised it, or try something these attempts did not.",
        );
        Some(out)
    }

    /// What a parent candidate achieved, as shown to the model: its status,
    /// its score and the end of the evaluator output.
    #[must_use]
    pub fn parent_feedback(status: &str, score: f64, evaluator_output: &str) -> String {
        let output = evaluator_output.trim();
        if output.is_empty() {
            format!("status: {status}\nscore: {score}")
        } else {
            format!("status: {status}\nscore: {score}\nevaluator output:\n{output}")
        }
    }

    /// True when `code` defines at least one top-level function (Python `def` /
    /// `async def` / `class`, Rust `fn`). Every rsicraft task asks for a
    /// function, so text without one is prose or a fragment, not a candidate.
    #[must_use]
    pub fn looks_like_program(code: &str, lang: CodeLanguage) -> bool {
        code.lines().any(|line| match lang {
            CodeLanguage::Python => {
                line.starts_with("def ")
                    || line.starts_with("async def ")
                    || line.starts_with("class ")
            }
            CodeLanguage::Rust => {
                let t = line.trim_start();
                t.starts_with("fn ") || t.starts_with("pub fn ")
            }
        })
    }

    #[must_use]
    pub fn build_user_prompt(
        op: SearchOperator,
        lang: CodeLanguage,
        task_desc: &str,
        parent_a_code: Option<&str>,
        parent_b_code: Option<&str>,
        parent_a_feedback: Option<&str>,
        parent_b_feedback: Option<&str>,
    ) -> String {
        const NO_RESULT: &str = "No result recorded.";
        let fence = lang.fence();
        match op {
            SearchOperator::Draft => {
                format!("### TASK SPECIFICATION\n{task_desc}\n\nGenerate the complete solution.")
            }
            SearchOperator::Improve => {
                format!(
                    "### TASK SPECIFICATION\n{}\n\n### PARENT CODE\n```{fence}\n{}\n```\n\n### PARENT RESULT\n{}\n\nProvide a version that scores higher.",
                    task_desc,
                    parent_a_code.unwrap_or_default(),
                    parent_a_feedback.unwrap_or(NO_RESULT)
                )
            }
            SearchOperator::Debug => {
                format!(
                    "### TASK SPECIFICATION\n{}\n\n### FAULTY CODE\n```{fence}\n{}\n```\n\n### EXECUTION FAILURE LOG\n{}\n\nProvide the debugged code.",
                    task_desc,
                    parent_a_code.unwrap_or_default(),
                    parent_a_feedback.unwrap_or(NO_RESULT)
                )
            }
            SearchOperator::Crossover => {
                format!(
                    "### TASK SPECIFICATION\n{}\n\n### PARENT A CODE\n```{fence}\n{}\n```\n\n### PARENT A RESULT\n{}\n\n### PARENT B CODE\n```{fence}\n{}\n```\n\n### PARENT B RESULT\n{}\n\nSynthesize a hybrid solution that scores higher than both.",
                    task_desc,
                    parent_a_code.unwrap_or_default(),
                    parent_a_feedback.unwrap_or(NO_RESULT),
                    parent_b_code.unwrap_or_default(),
                    parent_b_feedback.unwrap_or(NO_RESULT)
                )
            }
        }
    }

    /// Split the text after an opening fence into `(info_string, body)`.
    /// The body ends at the closing fence, or at the end of the text when the
    /// model was cut off before closing it.
    fn split_fence(after_open: &str) -> (&str, &str) {
        let (first_line, rest) = match after_open.find('\n') {
            Some(nl) => (
                after_open.get(..nl).unwrap_or(""),
                after_open.get(nl.saturating_add(1)..).unwrap_or(""),
            ),
            None => ("", after_open),
        };
        let tag = first_line.trim();
        let is_tag = tag
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '+' | '-' | '_' | '#' | '.'));
        // A first line that is not a bare info string is already code.
        let (tag, body) = if is_tag {
            (tag, rest)
        } else {
            ("", after_open)
        };
        let body = match body.find("```") {
            Some(end) => body.get(..end).unwrap_or(body),
            None => body,
        };
        (tag, body)
    }

    /// Remove the indentation shared by every non-blank line, then trim.
    /// Models often nest a code fence inside a markdown list, which indents the
    /// whole block and would make Python reject it.
    fn dedent(code: &str) -> String {
        let indent = code
            .lines()
            .filter(|l| !l.trim().is_empty())
            .map(|l| l.len() - l.trim_start_matches([' ', '\t']).len())
            .min()
            .unwrap_or(0);
        if indent == 0 {
            return code.trim().to_string();
        }
        code.lines()
            .map(|l| l.get(indent..).unwrap_or_else(|| l.trim_start()))
            .collect::<Vec<_>>()
            .join("\n")
            .trim()
            .to_string()
    }

    /// Pull the candidate source out of a raw model reply.
    ///
    /// Reasoning preambles (`<|channel>thought...<channel|>`, `<think>...</think>`)
    /// are dropped first. The first fence tagged as Python or Rust wins, then the
    /// first fence of any kind; the fence's info string is never part of the
    /// result. An unterminated fence (reply truncated at the token limit) yields
    /// everything after its opening line. Without any fence the trimmed text is
    /// returned as is.
    #[must_use]
    pub fn extract_code_block(text: &str) -> String {
        let mut body = text;
        if let Some(idx) = body.rfind("<channel|>") {
            if let Some(after) = body.get(idx.saturating_add("<channel|>".len())..) {
                body = after;
            }
        }
        if let Some(idx) = body.rfind("</think>") {
            if let Some(after) = body.get(idx.saturating_add("</think>".len())..) {
                body = after;
            }
        }

        let mut first_any: Option<&str> = None;
        let mut cursor = 0;
        while let Some(rel) = body.get(cursor..).and_then(|s| s.find("```")) {
            let open_end = cursor.saturating_add(rel).saturating_add(3);
            let Some(after_open) = body.get(open_end..) else {
                break;
            };
            let (tag, code) = Self::split_fence(after_open);
            if CODE_TAGS.contains(&tag.to_ascii_lowercase().as_str()) {
                return Self::dedent(code);
            }
            if first_any.is_none() {
                first_any = Some(code);
            }
            // Continue after this block's closing fence, if it has one.
            let Some(close_rel) = after_open.find("```") else {
                break;
            };
            cursor = open_end.saturating_add(close_rel).saturating_add(3);
        }

        Self::dedent(first_any.unwrap_or(body))
    }
}
