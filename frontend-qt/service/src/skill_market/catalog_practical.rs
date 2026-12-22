use super::SkillDef;

// Standalone procedures authored by MIPO; not upstream skill package downloads.
pub(crate) const ENTRIES: &[SkillDef] = &[
    SkillDef {
        id: "mipo-debugging",
        name: "故障定位 · Debugging",
        slug: "mipo-debugging",
        repo: "MIPO Official",
        author: "MIPO",
        stars: 0,
        category: "engineering",
        category_label: "工程与架构",
        tags: &["mipo-curated", "practical", "engineering"],
        summary: "从错误、日志和复现步骤定位第一处错误状态，并用回归验证修复。",
        description: "Investigate a reproducible defect, prove its root cause, and verify a focused repair.",
        triggers: &["debug a failure", "investigate a regression"],
        body: r#"# Debugging

Authored by MIPO. Use only tools and information available in this task; report missing inputs or capabilities.

## Triggers
debug a failure; investigate a regression

## Inputs
Expected behavior, actual behavior, the exact error, reproduction steps, and relevant code or logs.

## Procedure
1. Reproduce the smallest failing case and record the last correct state before the first incorrect state.
2. Trace the failing value through its direct producer and caller. Keep at most three evidence-backed hypotheses.
3. Disprove alternatives with a focused test or read-only observation. Apply a repair only after the responsible condition is proven.
4. Run the original reproduction and the nearest normal case, then report remaining uncertainty.

## Output
A root-cause explanation with source evidence, a minimal change, and the regression result.

## Verification
The original failure must fail before the repair and pass afterward; unrelated behavior must remain covered.
"#,
    },
    SkillDef {
        id: "mipo-code-review",
        name: "代码审查 · Code review",
        slug: "mipo-code-review",
        repo: "MIPO Official",
        author: "MIPO",
        stars: 0,
        category: "engineering",
        category_label: "工程与架构",
        tags: &["mipo-curated", "practical", "engineering"],
        summary: "按实际触发条件检查变更中的正确性、数据与权限问题。",
        description: "Review a code change for actionable correctness, security, and reliability defects.",
        triggers: &["review a diff", "check a pull request"],
        body: r#"# Code review

Authored by MIPO. Use only tools and information available in this task; report missing inputs or capabilities.

## Triggers
review a diff; check a pull request

## Inputs
A diff or commit range, expected behavior, affected callers, and available tests.

## Procedure
1. Read the changed behavior and its nearest callers before following surrounding code.
2. For each suspected defect, identify a concrete trigger, incorrect result, and evidence that the changed code causes it.
3. Check authorization, error handling, persistence, and compatibility only where the diff crosses those boundaries.
4. Report each proven issue with severity and a tight file/line reference; separate questions from findings.

## Output
A prioritized list of actionable findings, or a statement that no actionable defect was found plus verification limits.

## Verification
Every finding must have a reproducible or code-proven failure path; avoid style-only or speculative findings.
"#,
    },
    SkillDef {
        id: "mipo-regression-plan",
        name: "回归测试设计 · Regression plan",
        slug: "mipo-regression-plan",
        repo: "MIPO Official",
        author: "MIPO",
        stars: 0,
        category: "engineering",
        category_label: "工程与架构",
        tags: &["mipo-curated", "practical", "engineering"],
        summary: "把需求和已知故障转换成可执行、可判定的验收用例。",
        description: "Design a focused regression and acceptance test plan for a change.",
        triggers: &["plan regression tests", "write acceptance scenarios"],
        body: r#"# Regression plan

Authored by MIPO. Use only tools and information available in this task; report missing inputs or capabilities.

## Triggers
plan regression tests; write acceptance scenarios

## Inputs
The changed behavior, known failure, supported platforms, and existing test entrypoints.

## Procedure
1. Identify user-visible invariants and the smallest case that exposes the original failure.
2. Cover success, directly related failure, cancellation, and relevant boundary values.
3. Use deterministic fixtures for external services and state exactly which observations define pass or fail.
4. Map each case to a unit, integration, or UI test and record any scenario requiring a real device.

## Output
An ordered scenario table with setup, action, expected result, and the relevant execution command.

## Verification
Each case must detect a distinct plausible regression rather than repeat the implementation.
"#,
    },
    SkillDef {
        id: "mipo-ci-triage",
        name: "CI 排错 · CI triage",
        slug: "mipo-ci-triage",
        repo: "MIPO Official",
        author: "MIPO",
        stars: 0,
        category: "engineering",
        category_label: "工程与架构",
        tags: &["mipo-curated", "practical", "engineering"],
        summary: "从首个失败步骤区分代码、依赖、环境和不稳定测试问题。",
        description: "Diagnose a failing CI job using the earliest relevant error and reproduce its cause.",
        triggers: &["fix a CI failure", "explain a red build"],
        body: r#"# CI triage

Authored by MIPO. Use only tools and information available in this task; report missing inputs or capabilities.

## Triggers
fix a CI failure; explain a red build

## Inputs
The job URL or log, commit, failed command, runner platform, and dependency lockfiles.

## Procedure
1. Locate the first failing command and preserve the exact error instead of relying on the final job summary.
2. Compare its runner, toolchain, dependency versions, and inputs with the nearest passing run.
3. Run the failing command locally or in the same supported environment. Distinguish product defects from unavailable services and flaky timing.
4. Apply the smallest responsible change and rerun the failed job or document the exact remaining external blocker.

## Output
A cause classification, evidence, focused change, and rerun result.

## Verification
Do not mark CI fixed based only on a different local command passing or an unobserved rerun.
"#,
    },
    SkillDef {
        id: "mipo-ui-consistency",
        name: "界面一致性 · UI consistency",
        slug: "mipo-ui-consistency",
        repo: "MIPO Official",
        author: "MIPO",
        stars: 0,
        category: "design",
        category_label: "UI 与视觉",
        tags: &["mipo-curated", "practical", "design"],
        summary: "检查颜色、间距、组件状态与加载反馈的统一性。",
        description: "Audit interface consistency across related screens and interaction states.",
        triggers: &["audit UI consistency", "unify component behavior"],
        body: r#"# UI consistency

Authored by MIPO. Use only tools and information available in this task; report missing inputs or capabilities.

## Triggers
audit UI consistency; unify component behavior

## Inputs
Screenshots or running screens, the design tokens, shared components, and target window sizes.

## Procedure
1. Compare typography, spacing, alignment, borders, and colors against the existing shared components.
2. Check idle, loading, empty, error, disabled, and selected states for the same user action.
3. Locate the shared component or token responsible for each inconsistency before proposing local overrides.
4. Verify the proposed change in light and dark themes and with longer labels.

## Output
A short list of evidenced inconsistencies, their owning components, and concrete corrections.

## Verification
Review representative screens after the change; ensure state feedback remains visible and text is not clipped.
"#,
    },
    SkillDef {
        id: "mipo-accessibility",
        name: "无障碍检查 · Accessibility",
        slug: "mipo-accessibility",
        repo: "MIPO Official",
        author: "MIPO",
        stars: 0,
        category: "design",
        category_label: "UI 与视觉",
        tags: &["mipo-curated", "practical", "design"],
        summary: "检查键盘导航、可访问名称、焦点和减少动态效果。",
        description: "Review a user flow for keyboard, assistive-technology, contrast, and motion accessibility.",
        triggers: &["audit accessibility", "test keyboard navigation"],
        body: r#"# Accessibility

Authored by MIPO. Use only tools and information available in this task; report missing inputs or capabilities.

## Triggers
audit accessibility; test keyboard navigation

## Inputs
A screen or workflow, supported input methods, theme variants, and available accessibility inspection tools.

## Procedure
1. Complete the flow using only the keyboard and record missing focus targets or traps.
2. Inspect accessible names, roles, states, and error announcements for meaningful controls.
3. Check contrast, zoom or larger text, and reduced-motion behavior using measurable evidence.
4. Propose fixes at the component boundary and retest the exact keyboard and assistive path.

## Output
Issues grouped by affected user action, evidence, and a verifiable correction.

## Verification
Separate measured failures from untested assistive technologies; do not claim conformance from screenshots alone.
"#,
    },
    SkillDef {
        id: "mipo-responsive-layout",
        name: "窗口适配 · Responsive layout",
        slug: "mipo-responsive-layout",
        repo: "MIPO Official",
        author: "MIPO",
        stars: 0,
        category: "design",
        category_label: "UI 与视觉",
        tags: &["mipo-curated", "practical", "design"],
        summary: "验证小窗口、长文本与缩放条件下的布局和操作可达性。",
        description: "Check responsive behavior across supported window sizes and content lengths.",
        triggers: &["review responsive layout", "fix clipped controls"],
        body: r#"# Responsive layout

Authored by MIPO. Use only tools and information available in this task; report missing inputs or capabilities.

## Triggers
review responsive layout; fix clipped controls

## Inputs
Supported minimum and typical sizes, screenshots or source layouts, and representative long content.

## Procedure
1. Test the minimum supported size, a normal desktop size, and a wider layout.
2. Use long names, empty results, many items, and larger text to expose hidden overflow.
3. Check that scrolling, wrapping, flexible widths, and action placement preserve the task flow.
4. Change the owning layout constraints and compare the same scenarios afterward.

## Output
A size/state matrix and targeted layout corrections with before/after evidence.

## Verification
Every essential action must remain reachable; avoid fixing one width with an arbitrary fixed size.
"#,
    },
    SkillDef {
        id: "mipo-design-handoff",
        name: "设计交付 · Design handoff",
        slug: "mipo-design-handoff",
        repo: "MIPO Official",
        author: "MIPO",
        stars: 0,
        category: "design",
        category_label: "UI 与视觉",
        tags: &["mipo-curated", "practical", "design"],
        summary: "将页面设计整理为状态、交互、资源和验收要求。",
        description: "Turn a design or prototype into an implementation-ready interface handoff.",
        triggers: &["prepare a design handoff", "specify screen interactions"],
        body: r#"# Design handoff

Authored by MIPO. Use only tools and information available in this task; report missing inputs or capabilities.

## Triggers
prepare a design handoff; specify screen interactions

## Inputs
The design reference, audience, navigation flow, design tokens, and known product constraints.

## Procedure
1. Describe the main user goal and each screen transition using the supplied design.
2. List control states, validation, empty/error/loading behavior, and keyboard expectations.
3. Map reusable elements to existing components and identify required icons or assets.
4. Write acceptance examples and explicitly list unanswered product decisions.

## Output
A compact handoff containing layout rules, interactions, component mapping, and acceptance criteria.

## Verification
All behavior must trace to a reference or an explicit assumption; do not invent unsupported backend capabilities.
"#,
    },
    SkillDef {
        id: "mipo-requirements",
        name: "需求到验收 · Requirements",
        slug: "mipo-requirements",
        repo: "MIPO Official",
        author: "MIPO",
        stars: 0,
        category: "productivity",
        category_label: "效率与协同",
        tags: &["mipo-curated", "practical", "productivity"],
        summary: "将模糊需求拆成范围、约束和可验证的验收条件。",
        description: "Clarify a request into bounded work and testable acceptance criteria.",
        triggers: &["clarify requirements", "write acceptance criteria"],
        body: r#"# Requirements

Authored by MIPO. Use only tools and information available in this task; report missing inputs or capabilities.

## Triggers
clarify requirements; write acceptance criteria

## Inputs
The original request, intended users, current behavior, constraints, and available product evidence.

## Procedure
1. Restate the goal and distinguish current behavior from the desired result.
2. Resolve discoverable questions from the existing product or repository before asking the user.
3. Ask only for decisions that change scope, behavior, or tradeoffs, and record explicit defaults.
4. Produce numbered acceptance examples covering the main path and directly related failures.

## Output
A bounded specification with scope, decisions, dependencies, and observable acceptance criteria.

## Verification
An implementer should not need to guess product behavior; mark unresolved required decisions clearly.
"#,
    },
    SkillDef {
        id: "mipo-meeting-actions",
        name: "会议行动项 · Meeting actions",
        slug: "mipo-meeting-actions",
        repo: "MIPO Official",
        author: "MIPO",
        stars: 0,
        category: "productivity",
        category_label: "效率与协同",
        tags: &["mipo-curated", "practical", "productivity"],
        summary: "从会议记录提取决定、负责人、期限和未决问题。",
        description: "Convert supplied meeting notes into traceable decisions and action items.",
        triggers: &["summarize meeting actions", "extract decisions from notes"],
        body: r#"# Meeting actions

Authored by MIPO. Use only tools and information available in this task; report missing inputs or capabilities.

## Triggers
summarize meeting actions; extract decisions from notes

## Inputs
The transcript or notes, meeting date/timezone, attendee names, and the desired output format.

## Procedure
1. Separate discussion, confirmed decisions, action items, and open questions.
2. Attach an owner and due date only when the source provides them; otherwise mark them unassigned or unspecified.
3. Resolve relative dates against the meeting date and preserve meaningful disagreements.
4. Link important items to transcript timestamps or note sections and check for duplicates.

## Output
A concise meeting summary and an action table with owner, deadline, and source reference.

## Verification
Every decision and commitment must be supported by the notes; do not invent attendees or assignments.
"#,
    },
    SkillDef {
        id: "mipo-weekly-status",
        name: "工作周报 · Weekly status",
        slug: "mipo-weekly-status",
        repo: "MIPO Official",
        author: "MIPO",
        stars: 0,
        category: "productivity",
        category_label: "效率与协同",
        tags: &["mipo-curated", "practical", "productivity"],
        summary: "按证据汇总完成事项、进展、阻塞和下一步。",
        description: "Prepare a concise status report from verified work evidence.",
        triggers: &["write a weekly update", "summarize project progress"],
        body: r#"# Weekly status

Authored by MIPO. Use only tools and information available in this task; report missing inputs or capabilities.

## Triggers
write a weekly update; summarize project progress

## Inputs
The reporting period/timezone, commits or task records, known blockers, and intended audience.

## Procedure
1. Collect work evidence within the requested period and group related changes by outcome.
2. Separate completed work, ongoing work, blocked items, and planned next steps.
3. Use concrete results and validation evidence; distinguish a merged change from a published release.
4. Keep risks and required decisions actionable and omit unrelated activity.

## Output
A short report with outcomes, validation, blockers, and the next concrete steps.

## Verification
Dates and completion claims must match the evidence; do not present planned or attempted work as completed.
"#,
    },
    SkillDef {
        id: "mipo-sop",
        name: "流程文档 · SOP",
        slug: "mipo-sop",
        repo: "MIPO Official",
        author: "MIPO",
        stars: 0,
        category: "productivity",
        category_label: "效率与协同",
        tags: &["mipo-curated", "practical", "productivity"],
        summary: "把重复操作整理成有前置条件、检查点和恢复步骤的流程。",
        description: "Write a repeatable standard operating procedure for a supplied workflow.",
        triggers: &["write an SOP", "document a repeated workflow"],
        body: r#"# SOP

Authored by MIPO. Use only tools and information available in this task; report missing inputs or capabilities.

## Triggers
write an SOP; document a repeated workflow

## Inputs
The workflow goal, authorized operator, prerequisites, actual steps, failure cases, and completion evidence.

## Procedure
1. Identify the required inputs, permissions, tools, and starting state.
2. Write one action per step with an observable checkpoint after meaningful state changes.
3. Include the known failure and recovery path without inventing unsupported retries or bypasses.
4. Walk through the procedure against a safe example and remove assumptions hidden in wording.

## Output
An ordered SOP with prerequisites, steps, checkpoints, recovery, and completion criteria.

## Verification
A new operator must be able to follow it; confirm that commands and UI names match the current owning source.
"#,
    },
    SkillDef {
        id: "mipo-spreadsheet-cleanup",
        name: "表格清洗 · Data cleanup",
        slug: "mipo-spreadsheet-cleanup",
        repo: "MIPO Official",
        author: "MIPO",
        stars: 0,
        category: "office",
        category_label: "办公与文档",
        tags: &["mipo-curated", "practical", "office"],
        summary: "检查表头、重复项、类型和缺失值，并保留原始数据。",
        description: "Clean a supplied tabular dataset using explicit, auditable rules.",
        triggers: &["clean a spreadsheet", "normalize a CSV"],
        body: r#"# Data cleanup

Authored by MIPO. Use only tools and information available in this task; report missing inputs or capabilities.

## Triggers
clean a spreadsheet; normalize a CSV

## Inputs
The source file, field meanings, required output format, and confirmed handling rules for missing or duplicate values.

## Procedure
1. Inspect headers, row counts, types, duplicate keys, formulas, and missing values before editing.
2. Propose explicit normalization rules; preserve original data and avoid guessing ambiguous dates or identifiers.
3. Apply the rules to a separate output using an available spreadsheet or data tool.
4. Compare row counts, key uniqueness, changed values, formulas, and representative samples against the source.

## Output
The cleaned artifact and a compact change log stating rules, counts, and unresolved ambiguous rows.

## Verification
No silent row loss or type coercion; leading zeros, formulas, and original meaning must be preserved.
"#,
    },
    SkillDef {
        id: "mipo-data-analysis",
        name: "数据分析摘要 · Data analysis",
        slug: "mipo-data-analysis",
        repo: "MIPO Official",
        author: "MIPO",
        stars: 0,
        category: "office",
        category_label: "办公与文档",
        tags: &["mipo-curated", "practical", "office"],
        summary: "核对口径和分母后汇总指标、趋势及数据局限。",
        description: "Analyze a supplied dataset and explain findings with reproducible calculations.",
        triggers: &["analyze a dataset", "summarize spreadsheet trends"],
        body: r#"# Data analysis

Authored by MIPO. Use only tools and information available in this task; report missing inputs or capabilities.

## Triggers
analyze a dataset; summarize spreadsheet trends

## Inputs
The dataset, business question, metric definitions, date range, units, and relevant comparison groups.

## Procedure
1. Validate coverage, missingness, duplicate records, units, and the denominator for each metric.
2. Compute the requested aggregates with reproducible formulas or code using the available data tools.
3. Compare like-for-like periods or cohorts and investigate the largest anomalies.
4. Present findings with a suitable table or chart and state data limitations and uncertainty.

## Output
A reproducible analysis artifact, key findings, calculation definitions, and limitations.

## Verification
Reconcile totals with the source; distinguish correlation from causation and avoid extrapolating beyond the data.
"#,
    },
    SkillDef {
        id: "mipo-report",
        name: "结构化报告 · Report writing",
        slug: "mipo-report",
        repo: "MIPO Official",
        author: "MIPO",
        stars: 0,
        category: "office",
        category_label: "办公与文档",
        tags: &["mipo-curated", "practical", "office"],
        summary: "依据资料和目标读者组织结论、证据与行动建议。",
        description: "Write a structured report grounded in supplied or verified evidence.",
        triggers: &["write a research report", "prepare an evidence-based report"],
        body: r#"# Report writing

Authored by MIPO. Use only tools and information available in this task; report missing inputs or capabilities.

## Triggers
write a research report; prepare an evidence-based report

## Inputs
The audience, question, source material, required length, and output format.

## Procedure
1. Define the decision or question the report should help the reader address.
2. Group source evidence by claim and flag gaps, conflicts, and unsupported assertions.
3. Draft the main finding first, then supporting evidence, limitations, and actionable next steps.
4. Verify references, numbers, terminology, and document structure against the sources.

## Output
A concise report with source attribution, supporting facts, limitations, and useful actions.

## Verification
Every consequential factual claim must have support; label inference and avoid fabricated citations.
"#,
    },
    SkillDef {
        id: "mipo-presentation-outline",
        name: "演示稿大纲 · Presentation outline",
        slug: "mipo-presentation-outline",
        repo: "MIPO Official",
        author: "MIPO",
        stars: 0,
        category: "office",
        category_label: "办公与文档",
        tags: &["mipo-curated", "practical", "office"],
        summary: "围绕听众决策组织逐页信息、图示与讲解要点。",
        description: "Plan a presentation with a clear narrative and evidence for each slide.",
        triggers: &["outline a slide deck", "plan a presentation"],
        body: r#"# Presentation outline

Authored by MIPO. Use only tools and information available in this task; report missing inputs or capabilities.

## Triggers
outline a slide deck; plan a presentation

## Inputs
Audience, desired decision or takeaway, time budget, source material, and brand constraints.

## Procedure
1. Define the central message and the action expected from the audience.
2. Sequence context, problem, evidence, proposal, and next steps within the time budget.
3. For each slide specify one message, supporting evidence, an appropriate visual, and speaker notes.
4. Remove repeated claims and check that charts and quotations are supported by the source material.

## Output
A slide-by-slide outline with purpose, content, visual direction, and timing.

## Verification
The narrative must work within the allotted time; do not invent data, logos, testimonials, or completed outcomes.
"#,
    },
    SkillDef {
        id: "mipo-api-contract",
        name: "接口契约核对 · API contract",
        slug: "mipo-api-contract",
        repo: "MIPO Official",
        author: "MIPO",
        stars: 0,
        category: "architecture",
        category_label: "架构与文档",
        tags: &["mipo-curated", "practical", "architecture"],
        summary: "沿真实调用链检查字段、状态、错误和兼容性。",
        description: "Audit an API or RPC contract across its implementation and direct consumers.",
        triggers: &["review an API contract", "check request response compatibility"],
        body: r#"# API contract

Authored by MIPO. Use only tools and information available in this task; report missing inputs or capabilities.

## Triggers
review an API contract; check request response compatibility

## Inputs
The route or RPC, request/response definitions, direct caller, examples, and relevant tests.

## Procedure
1. Locate the owning contract and identify the exact fields or behavior under review.
2. Trace types, requiredness, allowed values, identifiers, nulls, and errors across the real producer and caller.
3. Compare examples and documentation with serialized output, including directly used alternate paths.
4. Propose the smallest compatible correction and a focused request/response regression case.

## Output
A contract mismatch list, affected consumers, concrete corrections, and payload verification.

## Verification
Use actual code or observed payloads; preserve established wire types unless a compatibility change is explicitly approved.
"#,
    },
    SkillDef {
        id: "mipo-adr",
        name: "架构决策记录 · ADR",
        slug: "mipo-adr",
        repo: "MIPO Official",
        author: "MIPO",
        stars: 0,
        category: "architecture",
        category_label: "架构与文档",
        tags: &["mipo-curated", "practical", "architecture"],
        summary: "记录问题、候选方案、选择依据和后续影响。",
        description: "Document a technical decision with explicit context, alternatives, and consequences.",
        triggers: &["write an ADR", "record an architecture decision"],
        body: r#"# ADR

Authored by MIPO. Use only tools and information available in this task; report missing inputs or capabilities.

## Triggers
write an ADR; record an architecture decision

## Inputs
The problem, constraints, considered alternatives, evidence, and confirmed decision owner.

## Procedure
1. State the concrete problem and constraints without embedding the preferred solution in the problem statement.
2. Compare realistic alternatives using the same criteria and available evidence.
3. Record the chosen option, rationale, consequences, rollout conditions, and reversal cost.
4. Label proposal versus accepted decision and link to the evidence or approval that establishes its status.

## Output
An ADR with status, context, alternatives, decision, consequences, and references.

## Verification
Do not invent acceptance or benchmarks; the decision must be traceable and its tradeoffs explicit.
"#,
    },
    SkillDef {
        id: "mipo-system-map",
        name: "系统关系图 · System map",
        slug: "mipo-system-map",
        repo: "MIPO Official",
        author: "MIPO",
        stars: 0,
        category: "architecture",
        category_label: "架构与文档",
        tags: &["mipo-curated", "practical", "architecture"],
        summary: "依据实际模块和数据流整理边界、调用与故障点。",
        description: "Map a system using verified modules, boundaries, and data flows.",
        triggers: &["map a system", "draw architecture data flows"],
        body: r#"# System map

Authored by MIPO. Use only tools and information available in this task; report missing inputs or capabilities.

## Triggers
map a system; draw architecture data flows

## Inputs
The repository or system description, the question to explain, and the desired diagram audience.

## Procedure
1. Identify the owning entrypoints and modules directly relevant to the question.
2. Trace requests, data ownership, persistence, and external dependencies using actual source evidence.
3. Draw only verified relationships with labeled direction and meaning; distinguish unknown or inferred links.
4. Check the diagram against representative source paths and add failure boundaries useful to the audience.

## Output
A compact architecture diagram and explanation with source references and explicit unknowns.

## Verification
Every node and edge should be traceable; do not depict planned components as deployed behavior.
"#,
    },
    SkillDef {
        id: "mipo-release-readiness",
        name: "发布前检查 · Release readiness",
        slug: "mipo-release-readiness",
        repo: "MIPO Official",
        author: "MIPO",
        stars: 0,
        category: "architecture",
        category_label: "架构与文档",
        tags: &["mipo-curated", "practical", "architecture"],
        summary: "核对构建、验证、版本、产物与回退准备，并区分准备和发布。",
        description: "Assess release readiness using verified build, test, artifact, and rollout evidence.",
        triggers: &["review release readiness", "prepare a release checklist"],
        body: r#"# Release readiness

Authored by MIPO. Use only tools and information available in this task; report missing inputs or capabilities.

## Triggers
review release readiness; prepare a release checklist

## Inputs
The intended version, commit, supported targets, release process, test results, and rollout authorization.

## Procedure
1. Confirm the exact code state and scope, including unresolved changes or failed checks.
2. Verify the required builds, focused regression tests, artifact names, checksums, and platform-specific requirements.
3. Check upgrade compatibility, rollback or recovery instructions, and ownership of deployment steps.
4. Report ready, blocked, and unverified items. Publish or deploy only when the user has authorized that action.

## Output
A release checklist linked to evidence, remaining blockers, and the exact next authorized action.

## Verification
A build or push alone does not prove publication; verify the destination release and installed version when publication is requested.
"#,
    },
];
