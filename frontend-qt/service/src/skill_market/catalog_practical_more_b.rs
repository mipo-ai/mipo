use super::SkillDef;

// Additional MIPO-curated practical skills: Engineering, Design, Productivity, Office, Architecture.
pub(crate) const ENTRIES: &[SkillDef] = &[
    SkillDef {
        id: "mipo-design-token-audit",
        name: "设计系统 · Design Token 一致性检查",
        slug: "mipo-design-token-audit",
        repo: "MIPO Official",
        author: "MIPO",
        stars: 0,
        category: "design",
        category_label: "UI 与视觉",
        tags: &["mipo-curated", "practical", "design"],
        summary: "消除硬编码色值、字号与间距，统一浅/深双主题的语义化 Token 映射。",
        description: "Audit UI components to eliminate hardcoded colors/spacing and enforce semantic light/dark design tokens.",
        triggers: &["audit design tokens", "fix dark mode colors", "ui consistency"],
        body: r#"# Design Token Consistency Audit

Authored by MIPO. Use only tools and information available in this task; report missing inputs or capabilities.

## Triggers
audit design tokens; fix dark mode colors; ui consistency

## Inputs
UI component files, theme manager token definitions, and light/dark visual screenshots.

## Procedure
1. Scan styles/QML for hardcoded hex colors, magic pixel radii, and mismatched border tokens.
2. Replace ad-hoc colors with semantic surface, text, muted, accent, border, and danger tokens.
3. Verify hover, active, disabled, and focus states in both light and dark modes.
4. Ensure borderless overlays and typography weights match sibling pages cleanly.

## Output
List of token replacements and verified light/dark visual parity summary.

## Verification
Zero orphaned hardcoded theme colors remain and light/dark contrast stays legible on every state.
"#,
    },
    SkillDef {
        id: "mipo-accessibility-wcag",
        name: "无障碍体验 · 键盘导航与对比度审计",
        slug: "mipo-accessibility-wcag",
        repo: "MIPO Official",
        author: "MIPO",
        stars: 0,
        category: "design",
        category_label: "UI 与视觉",
        tags: &["mipo-curated", "practical", "design"],
        summary: "检查 Tab 焦点顺序、Escape 关闭弹窗、WCAG 对比度与读屏语义标签。",
        description: "Verify keyboard navigation, focus rings, Escape handling, accessible names, and WCAG AA contrast ratios.",
        triggers: &["accessibility audit", "keyboard navigation", "wcag contrast"],
        body: r#"# Accessibility & Keyboard Navigation Audit

Authored by MIPO. Use only tools and information available in this task; report missing inputs or capabilities.

## Triggers
accessibility audit; keyboard navigation; wcag contrast

## Inputs
Interactive forms, modals, custom controls, and theme foreground/background colors.

## Procedure
1. Verify all interactive controls are keyboard-reachable in logical Tab order with visible focus cues.
2. Ensure modals and popups trap/return focus cleanly and dismiss on Escape.
3. Check contrast ratio >= 4.5:1 for normal text and >= 3:1 for large text/icons in both themes.
4. Add descriptive `Accessible.name`/ARIA labels for icon-only buttons.

## Output
Accessibility checklist findings and component fixes.

## Verification
Full task flow completes keyboard-only without pointer input or illegible labels.
"#,
    },
    SkillDef {
        id: "mipo-responsive-layout-qa",
        name: "响应式适配 · 多分辨率与防文本截断",
        slug: "mipo-responsive-layout-qa",
        repo: "MIPO Official",
        author: "MIPO",
        stars: 0,
        category: "design",
        category_label: "UI 与视觉",
        tags: &["mipo-curated", "practical", "design"],
        summary: "修复窄窗口组件重叠、长文本溢出和弹窗溢出视口边界问题。",
        description: "Fix narrow-viewport layout clipping, button wrapping, text truncation, and overflowing popups.",
        triggers: &["fix layout overflow", "responsive ui", "text elision"],
        body: r#"# Responsive Layout & Overflow QA

Authored by MIPO. Use only tools and information available in this task; report missing inputs or capabilities.

## Triggers
fix layout overflow; responsive ui; text elision

## Inputs
Affected views/dialogs, minimum supported window dimensions, and long localized strings.

## Procedure
1. Test views at narrow (e.g., 960x640) and wide desktop dimensions with longer zh-CN/en-US strings.
2. Replace fixed widths inside flexible rows with `Layout.fillWidth`, `wrapMode`, or `Text.ElideRight` + tooltips.
3. Add scrollable containers inside sidebars and modals so tall content never clips action buttons offscreen.
4. Verify alignment consistency across cards, headers, and bottom bars.

## Output
Responsive layout fixes with verified narrow/wide behavior.

## Verification
Zero overlapping controls or clipped primary actions at minimum supported viewport size.
"#,
    },
    SkillDef {
        id: "mipo-microcopy-i18n",
        name: "多语言文案 · 界面词条与提示规范",
        slug: "mipo-microcopy-i18n",
        repo: "MIPO Official",
        author: "MIPO",
        stars: 0,
        category: "design",
        category_label: "UI 与视觉",
        tags: &["mipo-curated", "practical", "design"],
        summary: "统一中英文术语、报错话术（原因+下一步操作）并消除遗漏未翻译词条。",
        description: "Standardize bilingual UI microcopy, actionable error messages, and complete localization dictionaries.",
        triggers: &["improve ui copy", "i18n translation", "rewrite error message"],
        body: r#"# UI Microcopy & i18n Standardization

Authored by MIPO. Use only tools and information available in this task; report missing inputs or capabilities.

## Triggers
improve ui copy; i18n translation; rewrite error message

## Inputs
Locale dictionary files, product terminology rules, and target UI strings.

## Procedure
1. Enforce canonical product naming and consistent verb phrasing across buttons and menus.
2. Rewrite vague failure alerts into clear 2-part messages: what failed + what the user should do next.
3. Ensure every `tr(key, fallback)` key exists cleanly in both Chinese and English catalogs.
4. Keep action labels concise (2-5 words) so toolbar pills stay compact.

## Output
Updated locale catalog entries and concise microcopy diffs.

## Verification
Switching runtime language updates every edited label with zero missing-key fallbacks.
"#,
    },
    SkillDef {
        id: "mipo-meeting-action-plan",
        name: "高效沟通 · 会议纪要与行动项拆解",
        slug: "mipo-meeting-action-plan",
        repo: "MIPO Official",
        author: "MIPO",
        stars: 0,
        category: "productivity",
        category_label: "效率与协同",
        tags: &["mipo-curated", "practical", "productivity"],
        summary: "从杂乱讨论记录中提炼决策结论、负责人、截止日期与待确认风险。",
        description: "Distill raw meeting notes or chat threads into crisp decisions, owners, deadlines, and open blockers.",
        triggers: &["summarize meeting", "extract action items", "write meeting minutes"],
        body: r#"# Meeting Minutes & Action Extraction

Authored by MIPO. Use only tools and information available in this task; report missing inputs or capabilities.

## Triggers
summarize meeting; extract action items; write meeting minutes

## Inputs
Meeting transcript, chat log, attendees, and project context.

## Procedure
1. Separate settled decisions from open discussions and tentative ideas without inventing agreement.
2. Convert every commitment into an actionable item: `[Owner] Action -> Deliverable / Due date`.
3. Highlight unresolved blockers that require follow-up decisions before work can start.
4. Keep summary scannable in under 60 seconds with clear bullet hierarchy.

## Output
Structured Markdown summary with Decisions, Action Items table, and Open Risks.

## Verification
Every listed decision and owner maps directly to explicit evidence in the provided notes.
"#,
    },
    SkillDef {
        id: "mipo-weekly-status-report",
        name: "进度同步 · 周报与里程碑汇报",
        slug: "mipo-weekly-status-report",
        repo: "MIPO Official",
        author: "MIPO",
        stars: 0,
        category: "productivity",
        category_label: "效率与协同",
        tags: &["mipo-curated", "practical", "productivity"],
        summary: "将提交记录、任务进展与线上数据汇总为高信噪比周报与下周计划。",
        description: "Synthesize commits, tickets, and metrics into concise weekly progress and risk reports.",
        triggers: &["write weekly report", "project status update", "summarize progress"],
        body: r#"# Weekly Status & Milestone Report

Authored by MIPO. Use only tools and information available in this task; report missing inputs or capabilities.

## Triggers
write weekly report; project status update; summarize progress

## Inputs
Git commits, completed tasks, metrics deltas, and upcoming sprint goals.

## Procedure
1. Group work by user/business outcome rather than raw commit timestamps.
2. Flag schedule risks or external dependencies early with proposed mitigation options.
3. State measurable verification metrics (tests, latency, releases shipped) cleanly without fluff.
4. Close with top 3 concrete priorities for the next cycle.

## Output
Concise stakeholder-ready status report (Shipped, In Progress, Risks, Next Week).

## Verification
All shipped claims and numbers reconcile directly with source commits and task logs.
"#,
    },
    SkillDef {
        id: "mipo-incident-postmortem",
        name: "事故复盘 · 无指责 Postmortem 报告",
        slug: "mipo-incident-postmortem",
        repo: "MIPO Official",
        author: "MIPO",
        stars: 0,
        category: "productivity",
        category_label: "效率与协同",
        tags: &["mipo-curated", "practical", "productivity"],
        summary: "按时间线、影响面、五问根因与预防性改进行动输出标准复盘文档。",
        description: "Produce blameless incident postmortems with exact timelines, impact metrics, 5-whys root cause, and preventive tasks.",
        triggers: &["write postmortem", "incident review", "rca report"],
        body: r#"# Blameless Incident Postmortem

Authored by MIPO. Use only tools and information available in this task; report missing inputs or capabilities.

## Triggers
write postmortem; incident review; rca report

## Inputs
Alert timestamps, mitigation steps, affected user scope, and root-cause logs.

## Procedure
1. Reconstruct an accurate UTC/local timeline covering Detection, Mitigation, and Full Resolution.
2. Quantify impact (duration, error rate, affected workflows) honestly without speculation.
3. Trace contributing technical and process factors (monitoring gaps, missing guards) blamelessly.
4. Assign concrete preventive engineering tasks with owners and verification criteria.

## Output
Blameless postmortem report with timeline, RCA, and tracked prevention items.

## Verification
Timeline timestamps are consistent and every corrective action addresses a documented gap.
"#,
    },
    SkillDef {
        id: "mipo-daily-task-planner",
        name: "任务拆解 · PR 与需求优先级排期",
        slug: "mipo-daily-task-planner",
        repo: "MIPO Official",
        author: "MIPO",
        stars: 0,
        category: "productivity",
        category_label: "效率与协同",
        tags: &["mipo-curated", "practical", "productivity"],
        summary: "把模糊大需求拆分成可独立验证与独立提交的小步骤序列。",
        description: "Decompose large ambiguous goals into ordered, independently verifiable implementation slices and commits.",
        triggers: &["break down task", "plan sprint work", "prioritize backlog"],
        body: r#"# Incremental Task & Sprint Breakdown

Authored by MIPO. Use only tools and information available in this task; report missing inputs or capabilities.

## Triggers
break down task; plan sprint work; prioritize backlog

## Inputs
Feature specification, technical constraints, team capacity, and dependency graph.

## Procedure
1. Identify the critical path and risky unknowns first (spike/verify assumptions before scaling code).
2. Split work into vertically deliverable slices where each slice builds, passes tests, and can be committed cleanly.
3. Define explicit Definition-of-Done commands for every slice.
4. Defer gold-plating until core user flows work end-to-end.

## Output
Ordered checklist with dependencies, owners/slices, and verification gates.

## Verification
No slice depends on circular unfinished work and every slice has a concrete check command.
"#,
    },
    SkillDef {
        id: "mipo-prd-spec-writer",
        name: "产品文档 · 需求规格书 (PRD) 编写",
        slug: "mipo-prd-spec-writer",
        repo: "MIPO Official",
        author: "MIPO",
        stars: 0,
        category: "office",
        category_label: "办公与文档",
        tags: &["mipo-curated", "practical", "office"],
        summary: "编写包含背景目标、用户流程、异常边界与验收标准的严谨 PRD 文档。",
        description: "Author clear Product Requirements Documents covering goals, non-goals, user flows, edge states, and acceptance criteria.",
        triggers: &["write prd", "product spec", "feature requirements"],
        body: r#"# Product Requirements Document (PRD)

Authored by MIPO. Use only tools and information available in this task; report missing inputs or capabilities.

## Triggers
write prd; product spec; feature requirements

## Inputs
Problem statement, target user persona, constraints, and desired business outcomes.

## Procedure
1. Frame Problem, Target Users, Success Metrics, and explicit Non-Goals first to keep scope tight.
2. Detail core happy paths alongside empty, loading, offline, permission-denied, and conflict states.
3. Specify measurable acceptance criteria ready for QA and engineering estimation.
4. List open questions separately so reviewers can resolve decisions rapidly.

## Output
Complete structured PRD Markdown document ready for engineering/design review.

## Verification
All stated acceptance criteria are testable and free of contradictory requirements.
"#,
    },
    SkillDef {
        id: "mipo-bilingual-tech-translation",
        name: "文档翻译 · 中英技术文档精准润色",
        slug: "mipo-bilingual-tech-translation",
        repo: "MIPO Official",
        author: "MIPO",
        stars: 0,
        category: "office",
        category_label: "办公与文档",
        tags: &["mipo-curated", "practical", "office"],
        summary: "保留代码块、命令参数与专业术语原意，完成地道的中英文技术文档互译。",
        description: "Translate technical documentation between Chinese and English while preserving code snippets, flags, and idiomatic accuracy.",
        triggers: &["translate docs", "polish english readme", "bilingual documentation"],
        body: r#"# Technical Bilingual Translation & Polishing

Authored by MIPO. Use only tools and information available in this task; report missing inputs or capabilities.

## Triggers
translate docs; polish english readme; bilingual documentation

## Inputs
Source Markdown/documentation text, target language, and glossary of preserved product/code names.

## Procedure
1. Keep CLI flags, API field names, file paths, and code blocks verbatim unless translating comments explicitly.
2. Use natural target-language syntax rather than literal word-for-word translation calques.
3. Verify headings, tables, links, and formatting anchors survive intact.
4. Flag ambiguous source phrases rather than guessing technical meaning.

## Output
Polished translated document with preserved Markdown structure and terminology table.

## Verification
All Markdown links, inline code spans, and parameter names match the source accurately.
"#,
    },
    SkillDef {
        id: "mipo-sop-runbook-author",
        name: "操作手册 · 标准化 SOP 与运维 Runbook",
        slug: "mipo-sop-runbook-author",
        repo: "MIPO Official",
        author: "MIPO",
        stars: 0,
        category: "office",
        category_label: "办公与文档",
        tags: &["mipo-curated", "practical", "office"],
        summary: "输出可复制粘贴执行、带前置检查与回滚步骤的团队操作手册 (Runbook)。",
        description: "Write step-by-step operational SOPs and emergency runbooks with pre-checks, exact commands, and rollback steps.",
        triggers: &["write runbook", "create sop", "ops playbook"],
        body: r#"# Operational SOP & Runbook Authoring

Authored by MIPO. Use only tools and information available in this task; report missing inputs or capabilities.

## Triggers
write runbook; create sop; ops playbook

## Inputs
Operational workflow, required permissions, target environments, and failure recovery steps.

## Procedure
1. State prerequisites, required roles, and blast radius clearly at the top of the runbook.
2. Provide copy-pasteable commands with explicit expected outputs for every step.
3. Include go/no-go checkpoints and tested rollback steps before any destructive mutation.
4. Keep placeholder variables unmistakably delimited (e.g. `<RELEASE_TAG>`).

## Output
Actionable Runbook Markdown with pre-flight, execution, verification, and rollback sections.

## Verification
A teammate unfamiliar with the system can follow every command sequentially without ambiguity.
"#,
    },
    SkillDef {
        id: "mipo-proposal-deck-outline",
        name: "方案汇报 · 技术/商务提案大纲",
        slug: "mipo-proposal-deck-outline",
        repo: "MIPO Official",
        author: "MIPO",
        stars: 0,
        category: "office",
        category_label: "办公与文档",
        tags: &["mipo-curated", "practical", "office"],
        summary: "按照痛点->方案->收益->落地路线图结构撰写高说服力提案与 PPT 大纲。",
        description: "Structure persuasive executive proposals and slide-by-slide presentation outlines backed by concrete trade-offs.",
        triggers: &["write proposal", "presentation outline", "pitch deck"],
        body: r#"# Executive Proposal & Presentation Outline

Authored by MIPO. Use only tools and information available in this task; report missing inputs or capabilities.

## Triggers
write proposal; presentation outline; pitch deck

## Inputs
Audience role, core problem, proposed solution, resource cost, and decision needed.

## Procedure
1. Open with an executive summary stating the problem cost, recommended choice, and expected ROI upfront.
2. Structure slides by "One Key Takeaway per Slide" backed by concrete data or comparison tables.
3. Explicitly address top 2-3 likely stakeholder objections (cost, risk, migration effort).
4. End with a phased rollout timeline and clear approval ask.

## Output
Slide-by-slide outline or proposal document ready for stakeholder review.

## Verification
Every claim aligns with factual inputs and culminates in an explicit next decision.
"#,
    },
    SkillDef {
        id: "mipo-email-client-comms",
        name: "对外邮件 · 客户沟通与发布公告",
        slug: "mipo-email-client-comms",
        repo: "MIPO Official",
        author: "MIPO",
        stars: 0,
        category: "office",
        category_label: "办公与文档",
        tags: &["mipo-curated", "practical", "office"],
        summary: "起草清晰克制的发布公告、变更通知、故障致歉或客户回复邮件。",
        description: "Draft concise, empathetic customer announcements, maintenance notices, and release emails.",
        triggers: &["draft email", "release announcement", "customer notice"],
        body: r#"# Professional Communications & Announcements

Authored by MIPO. Use only tools and information available in this task; report missing inputs or capabilities.

## Triggers
draft email; release announcement; customer notice

## Inputs
Recipient audience, core facts (dates, versions, action required), and desired tone.

## Procedure
1. Put the main action or impact in the subject line and opening two sentences.
2. Avoid internal jargon; explain technical changes in terms of user impact and required action.
3. Provide exact effective timestamps with timezone and clear support/escalation links.
4. Keep length concise and free of defensive filler.

## Output
Ready-to-send subject line and body copy tailored to the specified audience.

## Verification
Dates, version numbers, and user action steps match project facts with zero ambiguity.
"#,
    },
    SkillDef {
        id: "mipo-system-architecture-rfc",
        name: "系统架构 · RFC 与技术选型评审",
        slug: "mipo-system-architecture-rfc",
        repo: "MIPO Official",
        author: "MIPO",
        stars: 0,
        category: "architecture",
        category_label: "架构与文档",
        tags: &["mipo-curated", "practical", "architecture"],
        summary: "系统对比备选方案的复杂度、扩展性、运维成本与迁移风险，产出严谨 RFC。",
        description: "Author balanced Architecture RFCs comparing concrete options, failure modes, cost, and rollout paths.",
        triggers: &["write rfc", "architecture design", "tech stack comparison"],
        body: r#"# System Architecture RFC

Authored by MIPO. Use only tools and information available in this task; report missing inputs or capabilities.

## Triggers
write rfc; architecture design; tech stack comparison

## Inputs
System goals, scale/latency targets, existing stack constraints, and candidate options.

## Procedure
1. State non-functional constraints (scale, budget, consistency, team familiarity) before comparing designs.
2. Evaluate at least two viable options side-by-side with explicit pros, cons, and operational overhead.
3. Diagram data flow, failure boundaries, and backward-compatibility strategy during rollout.
4. Document rejected alternatives and the exact condition that would trigger revisiting the choice.

## Output
Comprehensive Architecture RFC with comparison matrix and phased migration plan.

## Verification
Proposed design directly satisfies all stated SLA and operational constraints without hidden dependencies.
"#,
    },
    SkillDef {
        id: "mipo-db-schema-migration",
        name: "数据库演进 · 零停机 Schema 迁移",
        slug: "mipo-db-schema-migration",
        repo: "MIPO Official",
        author: "MIPO",
        stars: 0,
        category: "architecture",
        category_label: "架构与文档",
        tags: &["mipo-curated", "practical", "architecture"],
        summary: "遵循 Expand-and-Contract 模式设计安全回滚、无锁表风险的数据库迁移。",
        description: "Design zero-downtime, backward-compatible database schema migrations using Expand-and-Contract phases.",
        triggers: &["database migration", "schema change", "zero downtime alter"],
        body: r#"# Zero-Downtime Database Schema Migration

Authored by MIPO. Use only tools and information available in this task; report missing inputs or capabilities.

## Triggers
database migration; schema change; zero downtime alter

## Inputs
Current schema, target schema changes, table sizes, and application deployment cadence.

## Procedure
1. Never combine destructive column drops/renames with code that still reads the old shape in one deploy.
2. Follow Expand (add nullable column/index) -> Backfill in throttled batches -> Switch reads/writes -> Contract (drop legacy).
3. Watch out for table locks on `ALTER TABLE` and use concurrent index creation where supported.
4. Write idempotent up/down verification queries and test against production-like row volumes.

## Output
Phased SQL migration scripts, backfill plan, and rollback instructions.

## Verification
Old and new application versions can coexist cleanly against the transitional schema without lock timeouts.
"#,
    },
    SkillDef {
        id: "mipo-event-driven-messaging",
        name: "异步解耦 · 消息队列与幂等消费设计",
        slug: "mipo-event-driven-messaging",
        repo: "MIPO Official",
        author: "MIPO",
        stars: 0,
        category: "architecture",
        category_label: "架构与文档",
        tags: &["mipo-curated", "practical", "architecture"],
        summary: "设计 Outbox 可靠投递、消费者幂等去重、顺序保证与死信队列重试。",
        description: "Design reliable event-driven workflows using transactional outbox, idempotent consumers, and dead-letter queues.",
        triggers: &["design message queue", "idempotent consumer", "event driven architecture"],
        body: r#"# Event-Driven Messaging & Idempotency

Authored by MIPO. Use only tools and information available in this task; report missing inputs or capabilities.

## Triggers
design message queue; idempotent consumer; event driven architecture

## Inputs
Producer/consumer services, delivery guarantees, ordering needs, and retry expectations.

## Procedure
1. Avoid dual-write inconsistencies by using transactional Outbox or atomic state persistence before publishing.
2. Give every event a unique `event_id` and `schema_version`; deduplicate safely on the consumer side.
3. Bound retries with exponential backoff before routing poison pills to a Dead-Letter Queue (DLQ) with alerting.
4. Document replay procedures from DLQ after consumer bug fixes.

## Output
Event contract schema, idempotency table design, and DLQ/replay specification.

## Verification
Duplicate message delivery and consumer restarts produce identical final state without lost events.
"#,
    },
    SkillDef {
        id: "mipo-observability-telemetry",
        name: "可观测性 · 日志 / 指标 / 链路追踪规划",
        slug: "mipo-observability-telemetry",
        repo: "MIPO Official",
        author: "MIPO",
        stars: 0,
        category: "architecture",
        category_label: "架构与文档",
        tags: &["mipo-curated", "practical", "architecture"],
        summary: "设计 RED/USE 黄金指标、结构化脱敏日志、TraceId 透传与低误报率告警。",
        description: "Design structured logging, RED golden metrics, distributed trace propagation, and actionable low-noise alerts.",
        triggers: &["add observability", "structured logging", "design alerts"],
        body: r#"# Observability & Telemetry Design

Authored by MIPO. Use only tools and information available in this task; report missing inputs or capabilities.

## Triggers
add observability; structured logging; design alerts

## Inputs
Service boundaries, critical user journeys, latency/error SLOs, and existing log sinks.

## Procedure
1. Propagate correlation/trace IDs across HTTP, IPC, and async queue hops.
2. Emit structured JSON logs at error/boundary transitions while redacting tokens, PII, and raw secrets.
3. Track Request rate, Error rate, and Duration histograms (RED) on every key boundary with bounded label cardinality.
4. Alert on user-impacting SLO burn rather than noisy single transient blips.

## Output
Telemetry schema, metric instrumentation plan, and SLO alert rules.

## Verification
End-to-end request traces correlate across components and zero sensitive credentials appear in logs.
"#,
    },
    SkillDef {
        id: "mipo-modular-monolith-refactor",
        name: "重构解耦 · 大文件拆分与模块边界整理",
        slug: "mipo-modular-monolith-refactor",
        repo: "MIPO Official",
        author: "MIPO",
        stars: 0,
        category: "engineering",
        category_label: "工程与架构",
        tags: &["mipo-curated", "practical", "engineering"],
        summary: "按职责拆分臃肿文件，消除循环依赖与重复分支，保持测试绿色迁移。",
        description: "Split oversized modules cleanly by cohesive responsibility while preserving behavior under existing tests.",
        triggers: &["split large file", "refactor module", "remove code duplication"],
        body: r#"# Modular Refactoring & File Decomposition

Authored by MIPO. Use only tools and information available in this task; report missing inputs or capabilities.

## Triggers
split large file; refactor module; remove code duplication

## Inputs
Oversized source files, coupled helpers, and existing unit/integration test suite.

## Procedure
1. Identify cohesive clusters (pure data helpers, state management, UI subviews, platform adapters) before moving code.
2. Keep public entrypoints and signals stable so callers remain unaffected during gradual extraction.
3. Extract shared helpers rather than copying similar blocks across files; avoid circular imports.
4. Re-register newly split build files (`CMakeLists.txt` / `mod.rs`) and run the test suite after each extract.

## Output
Smaller single-purpose source modules (< 850 lines each) and passing verification suite.

## Verification
All build targets compile cleanly and every unit/UI test passes with zero behavioral regressions.
"#,
    },
    SkillDef {
        id: "mipo-release-changelog-check",
        name: "版本发布 · 变更日志与发版核对单",
        slug: "mipo-release-changelog-check",
        repo: "MIPO Official",
        author: "MIPO",
        stars: 0,
        category: "productivity",
        category_label: "效率与协同",
        tags: &["mipo-curated", "practical", "productivity"],
        summary: "核对版本号同步、签名产物完整性、下载镜像同步与面向用户的 Release Notes。",
        description: "Verify release version bumps, cross-platform artifact completeness, mirror sync, and user-facing changelogs.",
        triggers: &["prepare release", "write changelog", "release checklist"],
        body: r#"# Release Preparation & Changelog Checklist

Authored by MIPO. Use only tools and information available in this task; report missing inputs or capabilities.

## Triggers
prepare release; write changelog; release checklist

## Inputs
Commits since last tag, version files across manifests, packaging scripts, and distribution targets.

## Procedure
1. Audit every version location (`CMakeLists.txt`, `Cargo.toml`, UI fallbacks, website metadata) for consistency.
2. Run offline unit, JS, C++, and QML regression suites before triggering cross-platform packaging.
3. Categorize Release Notes clearly (New Features, Improvements, Bug Fixes) in concise user language.
4. Confirm published artifacts, checksums, website download links, and update manifests match live URLs.

## Output
Verified release checklist, synchronized version diffs, and user-facing Release Notes.

## Verification
Every platform installer/updater artifact downloads cleanly and version endpoints advertise the new release.
"#,
    },
    SkillDef {
        id: "mipo-api-backward-compat",
        name: "接口演进 · 协议兼容与灰度废弃",
        slug: "mipo-api-backward-compat",
        repo: "MIPO Official",
        author: "MIPO",
        stars: 0,
        category: "architecture",
        category_label: "架构与文档",
        tags: &["mipo-curated", "practical", "architecture"],
        summary: "规划零破坏性的 REST/RPC 字段演进、双读双写兼容与版本下线观察期。",
        description: "Evolve API/RPC schemas backward-compatibly with additive fields, tolerance rules, and staged deprecation.",
        triggers: &["evolve api schema", "backward compatibility", "deprecate field"],
        body: r#"# Backward-Compatible API Evolution

Authored by MIPO. Use only tools and information available in this task; report missing inputs or capabilities.

## Triggers
evolve api schema; backward compatibility; deprecate field

## Inputs
Existing JSON/RPC contract, legacy client versions still in the field, and desired new fields.

## Procedure
1. Make new request fields optional with sensible defaults; never change semantic types or remove populated response fields abruptly.
2. Support both legacy and new field names during an explicit overlap window while logging legacy usage metrics.
3. Document contract version expectations, `min_platform_version`, and deprecation dates clearly.
4. Test old-client payloads against the new server handler in automated contract tests.

## Output
Compatible contract spec, adapter mapping code, and legacy-client regression tests.

## Verification
Existing older clients continue functioning cleanly against the updated API handler.
"#,
    },
];
