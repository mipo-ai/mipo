use super::SkillDef;

// Additional MIPO-curated practical skills: DevOps, AI & Data, Security & QA, and Engineering.
pub(crate) const ENTRIES: &[SkillDef] = &[
    SkillDef {
        id: "mipo-docker-compose-ops",
        name: "容器编排 · Docker Compose 运维",
        slug: "mipo-docker-compose-ops",
        repo: "MIPO Official",
        author: "MIPO",
        stars: 0,
        category: "devops",
        category_label: "运维与部署",
        tags: &["mipo-curated", "practical", "devops"],
        summary: "规范编写多服务 Dockerfile 与 Compose 编排，含健康检查、卷挂载与滚动重建。",
        description: "Author, debug, and safely roll out multi-service Docker Compose stacks with health checks and persistent volumes.",
        triggers: &["docker compose", "containerize service", "fix container health"],
        body: r#"# Docker Compose Operations

Authored by MIPO. Use only tools and information available in this task; report missing inputs or capabilities.

## Triggers
docker compose; containerize service; fix container health

## Inputs
Service topology, ports, environment variables, volume paths, and base runtime requirements.

## Procedure
1. Use multi-stage builds with non-root runtime users and minimal base images.
2. Define explicit healthcheck probes, restart policies, and dependency readiness conditions.
3. Separate secrets via environment files and verify persistent volume permissions across restarts.
4. Rebuild affected containers cleanly and inspect logs and listening ports after startup.

## Output
Updated container manifests, verified startup commands, and port/health status.

## Verification
All containers report healthy, required ports respond locally, and data persists across container recreation.
"#,
    },
    SkillDef {
        id: "mipo-ci-cd-pipeline",
        name: "流水线构建 · CI/CD 自动化",
        slug: "mipo-ci-cd-pipeline",
        repo: "MIPO Official",
        author: "MIPO",
        stars: 0,
        category: "devops",
        category_label: "运维与部署",
        tags: &["mipo-curated", "practical", "devops"],
        summary: "设计可缓存、离线可复现的构建与发布流水线，消除偶发依赖失败。",
        description: "Design fast, deterministic CI/CD build, test, and artifact release pipelines with proper caching and rollback guards.",
        triggers: &["setup ci pipeline", "speed up ci build", "automate release"],
        body: r#"# CI/CD Pipeline Automation

Authored by MIPO. Use only tools and information available in this task; report missing inputs or capabilities.

## Triggers
setup ci pipeline; speed up ci build; automate release

## Inputs
Target build matrix, test suites, artifact formats, and signing/publishing credentials scope.

## Procedure
1. Split fast lint/unit checks from heavier cross-platform packaging stages with clear cache keys.
2. Pin toolchain versions, enable lockfiles, and fail fast when artifacts or checksums are missing.
3. Never echo secrets or tokens into logs; verify dry-run or pre-release promotion gates.
4. Confirm artifact checksums and download URLs after publication.

## Output
CI workflow configuration, caching strategy, and release verification checklist.

## Verification
Clean-room build passes without manual intervention and outputs reproducible signed/hashed artifacts.
"#,
    },
    SkillDef {
        id: "mipo-linux-service-triage",
        name: "服务排障 · Linux 进程与端口诊断",
        slug: "mipo-linux-service-triage",
        repo: "MIPO Official",
        author: "MIPO",
        stars: 0,
        category: "devops",
        category_label: "运维与部署",
        tags: &["mipo-curated", "practical", "devops"],
        summary: "系统定位服务崩溃、端口冲突、磁盘满与 systemd/Nginx 502 问题。",
        description: "Diagnose Linux daemon crashes, port conflicts, systemd failures, disk exhaustion, and reverse-proxy 502 errors.",
        triggers: &["troubleshoot server", "fix 502 bad gateway", "check systemd service"],
        body: r#"# Linux Service Triage

Authored by MIPO. Use only tools and information available in this task; report missing inputs or capabilities.

## Triggers
troubleshoot server; fix 502 bad gateway; check systemd service

## Inputs
Service name, target host/port, observed HTTP or exit code, and access to logs or status commands.

## Procedure
1. Check disk space, memory pressure, listening sockets, and recent systemd/daemon logs before restarting anything.
2. Verify upstream bind address and port match the reverse-proxy configuration.
3. Apply the minimal configuration or restart fix and monitor active connections and error rate.
4. Document the root cause and permanent prevention rule.

## Output
Exact root cause, applied system/service fix, and post-restart health evidence.

## Verification
Daemon stays active, health endpoint returns 2xx, and zero error spikes appear in logs.
"#,
    },
    SkillDef {
        id: "mipo-nginx-tls-gateway",
        name: "网关与证书 · Nginx 反向代理",
        slug: "mipo-nginx-tls-gateway",
        repo: "MIPO Official",
        author: "MIPO",
        stars: 0,
        category: "devops",
        category_label: "运维与部署",
        tags: &["mipo-curated", "practical", "devops"],
        summary: "配置安全的 Nginx 反向代理、WebSocket 转发、Gzip 压缩与 HTTPS 自动续期。",
        description: "Configure hardened Nginx/Caddy reverse proxies with TLS, WebSocket upgrades, timeouts, and security headers.",
        triggers: &["configure nginx", "setup https proxy", "websocket proxy"],
        body: r#"# Nginx & TLS Reverse Proxy

Authored by MIPO. Use only tools and information available in this task; report missing inputs or capabilities.

## Triggers
configure nginx; setup https proxy; websocket proxy

## Inputs
Domain names, upstream host/ports, TLS certificate mode, and upload/timeout limits.

## Procedure
1. Configure upstream blocks, forwarded host/proto headers, and WebSocket Upgrade headers where required.
2. Enforce TLS 1.2/1.3, HSTS, client body limits, and appropriate proxy read timeouts for streaming endpoints.
3. Validate syntax (`nginx -t`) before reloading gracefully with zero downtime.
4. Probe HTTP->HTTPS redirect and target upstream routes externally.

## Output
Validated proxy configuration and live TLS/routing check results.

## Verification
Configuration test passes cleanly and target routes return expected status codes over HTTPS.
"#,
    },
    SkillDef {
        id: "mipo-k8s-rollout-guard",
        name: "集群发布 · Kubernetes 部署自检",
        slug: "mipo-k8s-rollout-guard",
        repo: "MIPO Official",
        author: "MIPO",
        stars: 0,
        category: "devops",
        category_label: "运维与部署",
        tags: &["mipo-curated", "practical", "devops"],
        summary: "检查 Deployment 资源配额、探针、滚动策略与 Pod CrashLoopBackOff。",
        description: "Inspect Kubernetes manifests and cluster rollouts for resource limits, probes, PDBs, and CrashLoopBackOff causes.",
        triggers: &["debug kubernetes pod", "review k8s manifest", "k8s rollout failed"],
        body: r#"# Kubernetes Rollout Guard

Authored by MIPO. Use only tools and information available in this task; report missing inputs or capabilities.

## Triggers
debug kubernetes pod; review k8s manifest; k8s rollout failed

## Inputs
Namespace, Deployment/StatefulSet YAML, pod events, and container logs.

## Procedure
1. Check `describe pod`, previous container logs, image pull status, and OOMKilled exit codes first.
2. Verify CPU/memory requests vs limits, liveness/readiness probe paths, and rollingUpdate maxUnavailable settings.
3. Apply the targeted manifest fix and wait for rollout status completion.
4. Keep a tested rollback command ready in case error budget degrades.

## Output
Diagnosed failure summary, updated manifest diff, and rollout health confirmation.

## Verification
All desired replicas reach Ready state and readiness probes pass without restarts.
"#,
    },
    SkillDef {
        id: "mipo-prompt-eval-harness",
        name: "提示词评测 · Prompt Eval 基准",
        slug: "mipo-prompt-eval-harness",
        repo: "MIPO Official",
        author: "MIPO",
        stars: 0,
        category: "data_ai",
        category_label: "AI 与数据",
        tags: &["mipo-curated", "practical", "data_ai"],
        summary: "用离线用例集与断言指标系统评测 Prompt 改动，防止主观调优回退。",
        description: "Build golden-dataset prompt evaluation suites with deterministic assertions and regression scoring.",
        triggers: &["evaluate prompt", "prompt regression", "ai eval suite"],
        body: r#"# Prompt Evaluation Harness

Authored by MIPO. Use only tools and information available in this task; report missing inputs or capabilities.

## Triggers
evaluate prompt; prompt regression; ai eval suite

## Inputs
Target prompt/workflow, representative input cases (normal + edge + adversarial), and grading rules.

## Procedure
1. Define 15-30 representative test inputs covering normal cases, edge boundaries, and refusal scenarios.
2. Establish binary or structured assertions (JSON schema, citation fidelity, latency, cost) before editing prompts.
3. Run baseline vs candidate prompt across the exact same seed/temperature settings.
4. Promote candidate only when pass rate improves without regressing safety or format checks.

## Output
Evaluation dataset spec, before/after pass-rate comparison table, and failing case analysis.

## Verification
Baseline and candidate runs are reproducible and schema/format assertions run automatically.
"#,
    },
    SkillDef {
        id: "mipo-rag-retrieval-tuning",
        name: "知识检索 · RAG 分块与重排优化",
        slug: "mipo-rag-retrieval-tuning",
        repo: "MIPO Official",
        author: "MIPO",
        stars: 0,
        category: "data_ai",
        category_label: "AI 与数据",
        tags: &["mipo-curated", "practical", "data_ai"],
        summary: "优化文档切分粒度、混合检索（关键词+向量）与上下文引用准确率。",
        description: "Tune document chunking, hybrid BM25 + vector retrieval, metadata filtering, and grounded citation accuracy.",
        triggers: &["improve rag accuracy", "tune chunking", "hybrid search"],
        body: r#"# RAG Retrieval Tuning

Authored by MIPO. Use only tools and information available in this task; report missing inputs or capabilities.

## Triggers
improve rag accuracy; tune chunking; hybrid search

## Inputs
Corpus characteristics, embedding/index schema, sample queries, and missed-retrieval examples.

## Procedure
1. Measure retrieval recall@K separately from generator answer quality to isolate search vs synthesis errors.
2. Adjust structure-aware chunking (headers, code blocks, overlap) and combine lexical BM25 with semantic similarity.
3. Enforce metadata pre-filtering and minimum relevance thresholds before feeding chunks to the prompt.
4. Require grounded citations or explicit insufficient-evidence responses.

## Output
Chunking and ranking configuration diff plus recall@K before/after metrics.

## Verification
Target queries retrieve ground-truth chunks within top K and unsupported claims are eliminated.
"#,
    },
    SkillDef {
        id: "mipo-sql-analytics-tuning",
        name: "数据分析 · SQL 报表与慢查询调优",
        slug: "mipo-sql-analytics-tuning",
        repo: "MIPO Official",
        author: "MIPO",
        stars: 0,
        category: "data_ai",
        category_label: "AI 与数据",
        tags: &["mipo-curated", "practical", "data_ai"],
        summary: "结合 EXPLAIN ANALYZE 消除全表扫描、编写精确指标聚合 SQL 与校验口径。",
        description: "Write accurate analytical SQL queries and eliminate full-table scans using EXPLAIN plans and composite indexes.",
        triggers: &["optimize slow sql", "write analytics query", "explain analyze"],
        body: r#"# SQL Analytics & Query Tuning

Authored by MIPO. Use only tools and information available in this task; report missing inputs or capabilities.

## Triggers
optimize slow sql; write analytics query; explain analyze

## Inputs
Database dialect, table schemas, business metric definition, and slow query or EXPLAIN output.

## Procedure
1. Clarify metric grain, deduplication rules, timezone boundaries, and NULL handling upfront.
2. Inspect `EXPLAIN ANALYZE` to locate sequential scans, cardinality misestimates, or N+1 loops.
3. Rewrite correlated subqueries into CTEs/window functions and design left-most-prefix composite indexes.
4. Cross-check row totals against a simpler reference query to guarantee numerical accuracy.

## Output
Optimized SQL query, index migration recommendations, and verified execution plan delta.

## Verification
Result counts reconcile with ground-truth checks and query latency drops measurably.
"#,
    },
    SkillDef {
        id: "mipo-data-pipeline-etl",
        name: "数据管道 · ETL 清洗与幂等入库",
        slug: "mipo-data-pipeline-etl",
        repo: "MIPO Official",
        author: "MIPO",
        stars: 0,
        category: "data_ai",
        category_label: "AI 与数据",
        tags: &["mipo-curated", "practical", "data_ai"],
        summary: "构建可断点续跑、带脏数据隔离与 Schema 校验的幂等清洗脚本。",
        description: "Build idempotent ETL ingestion scripts with schema validation, dead-letter quarantine, and watermark checkpoints.",
        triggers: &["build etl script", "clean csv json data", "idempotent import"],
        body: r#"# Idempotent ETL Data Pipeline

Authored by MIPO. Use only tools and information available in this task; report missing inputs or capabilities.

## Triggers
build etl script; clean csv json data; idempotent import

## Inputs
Source dataset schema/samples, destination format, deduplication key, and error tolerance policy.

## Procedure
1. Validate incoming records against explicit types/constraints and route malformed rows to a dead-letter log rather than silently dropping them.
2. Normalize timestamps, encodings (UTF-8), and numeric units deterministically.
3. Use upsert/merge semantics keyed by deterministic primary keys so re-running any batch produces identical output.
4. Emit batch counters (read, inserted, updated, quarantined) on completion.

## Output
Idempotent ingestion script, sample quarantine report, and summary metrics.

## Verification
Running the pipeline twice on identical data changes zero extra rows on the second pass.
"#,
    },
    SkillDef {
        id: "mipo-structured-extraction",
        name: "信息抽取 · 结构化 JSON 输出",
        slug: "mipo-structured-extraction",
        repo: "MIPO Official",
        author: "MIPO",
        stars: 0,
        category: "data_ai",
        category_label: "AI 与数据",
        tags: &["mipo-curated", "practical", "data_ai"],
        summary: "将非结构化文本、日志或合同安全抽取为严格可校验的 JSON Schema 数据。",
        description: "Extract structured JSON entities reliably from messy documents with strict schema validation and confidence flags.",
        triggers: &["extract structured data", "parse unstructured text", "json schema extraction"],
        body: r#"# Structured Information Extraction

Authored by MIPO. Use only tools and information available in this task; report missing inputs or capabilities.

## Triggers
extract structured data; parse unstructured text; json schema extraction

## Inputs
Raw source text samples and the target JSON Schema including nullable vs required fields.

## Procedure
1. Define strict schema fields with enums, ISO date/currency formats, and `null` rules when facts are absent (never fabricate missing values).
2. Normalize noisy OCR/whitespace artifacts and parse deterministically where regex/parsers suffice before calling an LLM.
3. Validate every output payload against JSON Schema and retry or flag schema violations.
4. Return source span citations for high-risk extracted fields.

## Output
Target JSON schema, extraction pipeline, and schema validation pass rate.

## Verification
100% of produced records pass JSON Schema validation without invented values.
"#,
    },
    SkillDef {
        id: "mipo-security-audit",
        name: "安全审计 · OWASP 漏洞扫描与修复",
        slug: "mipo-security-audit",
        repo: "MIPO Official",
        author: "MIPO",
        stars: 0,
        category: "security_qa",
        category_label: "安全与测试",
        tags: &["mipo-curated", "practical", "security_qa"],
        summary: "系统排查注入、越权 IDOR、CSRF、敏感日志泄露与弱密钥等安全隐患。",
        description: "Audit application endpoints, auth flows, and file operations against OWASP Top 10 risks with verified patches.",
        triggers: &["security audit", "check vulnerabilities", "owasp review"],
        body: r#"# Application Security Audit

Authored by MIPO. Use only tools and information available in this task; report missing inputs or capabilities.

## Triggers
security audit; check vulnerabilities; owasp review

## Inputs
Target routes/modules, authentication/authorization model, and external input entry points.

## Procedure
1. Trace every untrusted input (HTTP params, headers, files, IPC, shell args) to SQL/shell/path/DOM sinks.
2. Check object-level ownership on every read/write endpoint to prevent IDOR and missing role checks.
3. Inspect secret handling, token storage, CORS policies, and error responses for stack/credential leakage.
4. Remediate confirmed issues using parameterized queries, canonical path containment, and least-privilege checks.

## Output
Severity-ranked findings list with file/line evidence and verified remediation diffs.

## Verification
Regression security tests prove unauthorized or malformed inputs are rejected safely.
"#,
    },
    SkillDef {
        id: "mipo-auth-session-hardening",
        name: "鉴权加固 · JWT / Session 与权限校验",
        slug: "mipo-auth-session-hardening",
        repo: "MIPO Official",
        author: "MIPO",
        stars: 0,
        category: "security_qa",
        category_label: "安全与测试",
        tags: &["mipo-curated", "practical", "security_qa"],
        summary: "规范化登录态轮换、RBAC 权限边界、防重放与密码/Token 安全存储。",
        description: "Design and audit authentication, token refresh rotation, RBAC authorization gates, and secure credential storage.",
        triggers: &["review auth flow", "harden jwt session", "rbac permissions"],
        body: r#"# Auth & Session Hardening

Authored by MIPO. Use only tools and information available in this task; report missing inputs or capabilities.

## Triggers
review auth flow; harden jwt session; rbac permissions

## Inputs
Auth architecture, token lifetimes, storage mechanism, and protected endpoint list.

## Procedure
1. Enforce short-lived access tokens, rotating refresh tokens with reuse detection, and server-side revocation on logout.
2. Verify signature algorithms explicitly, validate issuer/audience/expiry, and use constant-time secret comparisons.
3. Centralize RBAC middleware rather than trusting client-supplied user IDs or role flags.
4. Keep credentials out of logs, URL query strings, and plaintext config caches.

## Output
Hardened auth specification, middleware diffs, and negative test results.

## Verification
Expired, tampered, and lower-privilege tokens consistently fail with 401/403 responses.
"#,
    },
    SkillDef {
        id: "mipo-e2e-ui-testing",
        name: "端到端测试 · UI 与浏览器回归测试",
        slug: "mipo-e2e-ui-testing",
        repo: "MIPO Official",
        author: "MIPO",
        stars: 0,
        category: "security_qa",
        category_label: "安全与测试",
        tags: &["mipo-curated", "practical", "security_qa"],
        summary: "构建无脆弱 sleep 的稳定 E2E/QML 测试用例，覆盖关键用户链路与报错恢复。",
        description: "Write deterministic end-to-end browser and desktop UI tests using resilient locators and explicit state waits.",
        triggers: &["write e2e test", "ui regression test", "fix flaky test"],
        body: r#"# End-to-End UI Testing

Authored by MIPO. Use only tools and information available in this task; report missing inputs or capabilities.

## Triggers
write e2e test; ui regression test; fix flaky test

## Inputs
Critical user flows, test runner environment, and failing/flaky test assertions.

## Procedure
1. Replace fixed `sleep` timers with condition-based waits on DOM/QML readiness and settled network state.
2. Isolate test state per run so parallel execution cannot share dirty cookies, temp files, or DB rows.
3. Assert both happy-path UI state and visible error recovery when backend requests fail.
4. Run the full UI test target headlessly and inspect failure screenshots/logs when any step breaks.

## Output
Deterministic E2E/UI test cases and verified pass execution log.

## Verification
Suite passes cleanly across consecutive runs without timing-dependent skips.
"#,
    },
    SkillDef {
        id: "mipo-dependency-license-check",
        name: "供应链检查 · 依赖漏洞与许可证审计",
        slug: "mipo-dependency-license-check",
        repo: "MIPO Official",
        author: "MIPO",
        stars: 0,
        category: "security_qa",
        category_label: "安全与测试",
        tags: &["mipo-curated", "practical", "security_qa"],
        summary: "检查 Cargo/npm/pip 依赖树的高危 CVE、锁定版本漂移与商业许可证兼容性。",
        description: "Audit Cargo, npm, and Python lockfiles for critical CVEs, unpinned dependencies, and license compatibility.",
        triggers: &["check dependencies", "audit packages", "license compliance"],
        body: r#"# Dependency & License Audit

Authored by MIPO. Use only tools and information available in this task; report missing inputs or capabilities.

## Triggers
check dependencies; audit packages; license compliance

## Inputs
Lockfiles (`Cargo.lock`, `package-lock.json`, `requirements.txt`), target policy, and runtime OS constraints.

## Procedure
1. Verify all production dependencies are pinned in committed lockfiles without floating git/latest specs.
2. Inspect high/critical advisories, checking whether the vulnerable code path is actually reachable in this app.
3. Flag copyleft/restrictive licenses (GPL/AGPL) when incompatible with distribution terms.
4. Upgrade minimal compatible versions and rerun build + unit tests.

## Output
Dependency risk table, recommended minimal upgrades, and verified post-upgrade test status.

## Verification
Lockfiles stay consistent cleanly and all unit/integration tests pass after any bump.
"#,
    },
    SkillDef {
        id: "mipo-chaos-resilience-check",
        name: "容错测试 · 超时重试与弱网演练",
        slug: "mipo-chaos-resilience-check",
        repo: "MIPO Official",
        author: "MIPO",
        stars: 0,
        category: "security_qa",
        category_label: "安全与测试",
        tags: &["mipo-curated", "practical", "security_qa"],
        summary: "验证网络超时、断连重连、重试退避与部分失败时的降级提示体验。",
        description: "Test client and backend resilience against timeouts, offline drops, rate limits, and partial upstream failures.",
        triggers: &["test error handling", "retry backoff", "offline resilience"],
        body: r#"# Timeout & Resilience Testing

Authored by MIPO. Use only tools and information available in this task; report missing inputs or capabilities.

## Triggers
test error handling; retry backoff; offline resilience

## Inputs
Client/server network calls, retry/timeout policies, and error UI components.

## Procedure
1. Ensure every outbound network request and subprocess specifies bounded connect/read timeouts.
2. Verify retries use bounded exponential backoff + jitter and are strictly limited to idempotent operations.
3. Simulate timeouts, 429/503 responses, and malformed payloads to verify clean UI error messages and non-blocking recovery.
4. Confirm in-flight loading indicators reset reliably on failure or cancellation.

## Output
Resilience checklist audit, timeout/retry fixes, and fault-injection test evidence.

## Verification
Simulated failures never wedge spinners, crash processes, or corrupt persisted state.
"#,
    },
    SkillDef {
        id: "mipo-qt-qml-architecture",
        name: "桌面开发 · Qt / QML 性能与组件规范",
        slug: "mipo-qt-qml-architecture",
        repo: "MIPO Official",
        author: "MIPO",
        stars: 0,
        category: "engineering",
        category_label: "工程与架构",
        tags: &["mipo-curated", "practical", "engineering"],
        summary: "排查 QML 绑定循环、Layout 定位冲突、qmllint 告警与异步 C++ 桥接卡顿。",
        description: "Build clean Qt 6 / QML desktop modules free of binding loops, layout conflicts, and UI-thread stalls.",
        triggers: &["fix qml warning", "qt qml performance", "qmllint"],
        body: r#"# Qt / QML Architecture & Tuning

Authored by MIPO. Use only tools and information available in this task; report missing inputs or capabilities.

## Triggers
fix qml warning; qt qml performance; qmllint

## Inputs
Target QML/C++ files, `CMakeLists.txt` QML module definitions, and `qmllint` or runtime warnings.

## Procedure
1. Keep every QML/JS asset registered in `qt_add_qml_module` and eliminate hardcoded absolute paths.
2. Never mix `anchors.*` with `Layout.*` on the same item; avoid `width`/`height` directly inside `RowLayout`/`ColumnLayout`.
3. Move heavy filesystem, SQLite, or HTTP work off the GUI thread into C++/Rust background tasks.
4. Run `qmllint` and headless `QT_QPA_PLATFORM=offscreen` QML tests after edits.

## Output
Clean QML/C++ components with zero syntax errors and passing offscreen UI tests.

## Verification
`qmllint` reports zero syntax/compiler errors and `ctest` passes headlessly.
"#,
    },
    SkillDef {
        id: "mipo-rust-service-design",
        name: "Rust 开发 · 错误处理与并发安全",
        slug: "mipo-rust-service-design",
        repo: "MIPO Official",
        author: "MIPO",
        stars: 0,
        category: "engineering",
        category_label: "工程与架构",
        tags: &["mipo-curated", "practical", "engineering"],
        summary: "消除生产代码 unwrap 崩溃点、统一结构化错误码与进程生命周期管控。",
        description: "Design panic-free Rust host services with structured errors, bounded timeouts, and safe subprocess cleanup.",
        triggers: &["rust error handling", "fix rust panic", "rust service"],
        body: r#"# Safe Rust Service Engineering

Authored by MIPO. Use only tools and information available in this task; report missing inputs or capabilities.

## Triggers
rust error handling; fix rust panic; rust service

## Inputs
Target Rust crate/module, error enum types, and I/O or IPC boundaries.

## Procedure
1. Eliminate `.unwrap()` and `.expect()` on runtime inputs, network responses, and filesystem calls; propagate typed errors.
2. Keep locks short-lived and never hold `Mutex` guards across blocking I/O or recursive callbacks.
3. Manage spawned child processes explicitly (process groups, wait/reap, graceful shutdown).
4. Write isolated unit tests using unique temp directories with deterministic cleanup.

## Output
Panic-free Rust code diff and passing unit test execution output.

## Verification
`cargo test --offline` passes with zero panics or leaked temporary state.
"#,
    },
    SkillDef {
        id: "mipo-git-conflict-recovery",
        name: "版本控制 · Git 冲突解决与历史整理",
        slug: "mipo-git-conflict-recovery",
        repo: "MIPO Official",
        author: "MIPO",
        stars: 0,
        category: "engineering",
        category_label: "工程与架构",
        tags: &["mipo-curated", "practical", "engineering"],
        summary: "安全处理 Rebase/Merge 冲突、定位问题引入提交 (bisect) 与分功能干净提交。",
        description: "Resolve tricky Git merges, bisect regressions cleanly, and curate atomic per-feature commits without losing work.",
        triggers: &["resolve git conflict", "git bisect", "clean commit history"],
        body: r#"# Git Conflict Recovery & History Hygiene

Authored by MIPO. Use only tools and information available in this task; report missing inputs or capabilities.

## Triggers
resolve git conflict; git bisect; clean commit history

## Inputs
Repository status, conflicting file hunks or regression symptoms, and target branch state.

## Procedure
1. Inspect `git status` and untracked large artifacts before staging or resetting anything.
2. During conflict resolution, read both sides in full intent rather than blindly picking ours/theirs.
3. Verify compilation and tests right after resolving conflicts and before finishing merge/rebase.
4. Keep commits scoped cleanly per completed feature, excluding temporary logs or media outputs.

## Output
Clean working tree with resolved files, verified tests, and atomic feature commits.

## Verification
Zero conflict markers remain in the tree and the full test suite passes after final commit.
"#,
    },
    SkillDef {
        id: "mipo-performance-profiling",
        name: "性能剖析 · CPU / 内存与冷启动优化",
        slug: "mipo-performance-profiling",
        repo: "MIPO Official",
        author: "MIPO",
        stars: 0,
        category: "engineering",
        category_label: "工程与架构",
        tags: &["mipo-curated", "practical", "engineering"],
        summary: "用基线指标定位冷启动耗时、内存泄漏、重复渲染与热路径分配。",
        description: "Profile startup latency, UI frame drops, allocations, and memory growth against measured baselines.",
        triggers: &["profile performance", "reduce startup time", "fix memory leak"],
        body: r#"# Performance & Startup Profiling

Authored by MIPO. Use only tools and information available in this task; report missing inputs or capabilities.

## Triggers
profile performance; reduce startup time; fix memory leak

## Inputs
Slow operation, measurable latency/memory baseline, and profiler or timing measurements.

## Procedure
1. Measure baseline latency, memory RSS, or frame time before making any optimization claim.
2. Find the top bottleneck via timing spans or profiler output (lazy-load heavy views, batch I/O, reuse caches).
3. Apply one focused change at a time and re-measure under identical conditions.
4. Confirm functional correctness and edge behavior did not regress alongside speedup.

## Output
Before/after benchmark comparison and minimal targeted optimization diff.

## Verification
Measured metric improves consistently and all existing functional tests continue to pass.
"#,
    },
    SkillDef {
        id: "mipo-caching-rate-limit",
        name: "高并发 · 缓存策略与限流降级",
        slug: "mipo-caching-rate-limit",
        repo: "MIPO Official",
        author: "MIPO",
        stars: 0,
        category: "engineering",
        category_label: "工程与架构",
        tags: &["mipo-curated", "practical", "engineering"],
        summary: "设计 TTL 缓存失效、防止缓存击穿雪崩，以及合理的令牌桶限流策略。",
        description: "Implement TTL caching, stampede protection, and token-bucket rate limiting without stale-data hazards.",
        triggers: &["add caching", "rate limit api", "prevent cache stampede"],
        body: r#"# Caching & Rate Limiting Design

Authored by MIPO. Use only tools and information available in this task; report missing inputs or capabilities.

## Triggers
add caching; rate limit api; prevent cache stampede

## Inputs
Read/write QPS ratio, freshness SLA, key cardinality, and burst traffic limits.

## Procedure
1. Pick explicit cache keys (including tenant/locale/version dimensions) and bounded memory eviction (`LRU`/max entries).
2. Protect against cache stampede via single-flight coalescing and jittered TTLs.
3. Apply explicit rate-limit headers (`Retry-After`) and atomic counters at API boundaries.
4. Invalidate or version-bump cached entries deterministically on mutating writes.

## Output
Cache/rate-limiter implementation with eviction bounds and invalidation hooks.

## Verification
Concurrent burst tests respect rate limits and write mutations never serve stale values beyond SLA.
"#,
    },
];
