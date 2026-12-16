use super::SkillDef;

pub(crate) const ENTRIES: &[SkillDef] = &[
    // ==================== 1. engineering (工程与架构 · 10) ====================
    SkillDef {
        id: "mattpocock-skills",
        name: "mattpocock/skills",
        slug: "mattpocock-engineering-skills",
        repo: "mattpocock/skills",
        author: "Matt Pocock",
        stars: 329_056,
        category: "engineering",
        category_label: "工程与架构",
        tags: &["TypeScript", "架构设计", "重构", "TDD"],
        summary: "实战工程师的 AI 编程技能集：覆盖架构规划、严格 TypeScript 类型推导、PRD 拆解与测试驱动重构。",
        description: "Skills for real engineers: vertical-slice architecture, strict TypeScript discipline, test-first implementation, and clean refactoring.",
        triggers: &["write-a-prd", "tdd-refactor", "strict-typescript", "architecture-plan"],
        body: "## Core Engineering Workflow (mattpocock/skills)\n\n\
1. **Plan Before Coding**: Clarify scope, boundaries, and vertical slices before writing files.\n\
2. **Make Invalid States Unrepresentable**: Model domain invariants with discriminated unions, branded primitives, and narrow public interfaces.\n\
3. **Vertical-Slice Tests First**: Write behavior-focused tests against public contracts rather than brittle internal mocks.\n\
4. **Small Single-Purpose Changes**: Keep functions shallow with early returns and zero duplicate logic.",
    },
    SkillDef {
        id: "obra-superpowers",
        name: "obra/superpowers",
        slug: "obra-superpowers",
        repo: "obra/superpowers",
        author: "Jesse Vincent",
        stars: 322_933,
        category: "engineering",
        category_label: "工程与架构",
        tags: &["代理工作流", "系统调试", "头脑风暴", "验证"],
        summary: "现象级 Agent 工程方法论：涵盖需求头脑风暴、实施计划拆解、子代理协同、TDD 与根因调试闭环。",
        description: "Agentic software development methodology combining brainstorming, execution planning, systematic root-cause debugging, and verification.",
        triggers: &["brainstorming", "systematic-debugging", "writing-plans", "verification-before-completion"],
        body: "## Superpowers Agentic Methodology (obra/superpowers)\n\n\
1. **Root-Cause First Debugging**: Never apply blind patches; reproduce reliably, trace data flow backward, inspect assumptions, and verify root cause before fixing.\n\
2. **Design Then Execute**: Draft clear step-by-step plans with explicit file targets and exit criteria.\n\
3. **Evidence Over Claims**: Run real build, lint, and test suites after final edits and report only directly observed outcomes.",
    },
    SkillDef {
        id: "dietrichgebert-ponytail",
        name: "DietrichGebert/ponytail",
        slug: "ponytail-senior-discipline",
        repo: "DietrichGebert/ponytail",
        author: "Dietrich Gebert",
        stars: 195_702,
        category: "engineering",
        category_label: "工程与架构",
        tags: &["YAGNI", "极简主义", "反过度设计", "高质量"],
        summary: "资深工程师极简纪律技能：严格遵守 YAGNI，拒绝多余抽象与代码膨胀，追求最小清晰可控的实现。",
        description: "Minimalist senior developer discipline enforcing YAGNI, clean direct code, and zero unnecessary abstractions.",
        triggers: &["minimal-diff", "yagni-review", "senior-simplicity"],
        body: "## Ponytail Senior Engineering Discipline (DietrichGebert/ponytail)\n\n\
1. **Minimize Complexity**: Prefer simple, cohesive functions and flat control flow over speculative wrappers.\n\
2. **Surgical Edits**: Only change code required by the task; keep existing working architecture intact.",
    },
    SkillDef {
        id: "addyosmani-agent-skills",
        name: "addyosmani/agent-skills",
        slug: "addyosmani-web-quality",
        repo: "addyosmani/agent-skills",
        author: "Addy Osmani",
        stars: 119_418,
        category: "engineering",
        category_label: "工程与架构",
        tags: &["性能优化", "核心指标", "可访问性", "工程规范"],
        summary: "生产级前端与性能工程技能：聚焦渲染性能、懒加载策略、状态稳定性、可访问性与线上故障预防。",
        description: "Production-grade web engineering skills covering runtime performance, accessibility, resilience, and measurable quality metrics.",
        triggers: &["perf-audit", "a11y-check", "production-readiness"],
        body: "## Production Web & Performance Skills (addyosmani/agent-skills)\n\n\
1. **Performance Budgets**: Avoid blocking work on startup, cache/paginate expensive queries, and keep frame times responsive.\n\
2. **Accessibility & Keyboard Flow**: Ensure focus order, labels, readable contrast, and keyboard navigation work out of the box.",
    },
    SkillDef {
        id: "vercel-labs-agent-skills",
        name: "vercel-labs/agent-skills",
        slug: "vercel-fullstack-engineering",
        repo: "vercel-labs/agent-skills",
        author: "Vercel Labs",
        stars: 96_840,
        category: "engineering",
        category_label: "工程与架构",
        tags: &["全栈工程", "部署规范", "边缘计算", "React"],
        summary: "Vercel 官方全栈研发技能集：覆盖服务端渲染边界、边缘缓存策略、并发安全与零停机上线检查。",
        description: "Full-stack web application skills for streaming SSR, caching boundaries, concurrency safety, and edge deployments.",
        triggers: &["vercel-ssr", "edge-cache-audit", "react-best-practices"],
        body: "## Full-Stack Deployment & Runtime Hygiene (vercel-labs/agent-skills)\n\n\
1. **Boundary Discipline**: Keep secrets strictly server-side, validate request schemas at ingress, and stream incremental responses.\n\
2. **Eliminate Waterfalls**: Co-locate independent async fetches in parallel instead of sequential awaits.",
    },
    SkillDef {
        id: "trailofbits-skills",
        name: "trailofbits/skills",
        slug: "trailofbits-security-skills",
        repo: "trailofbits/skills",
        author: "Trail of Bits",
        stars: 84_520,
        category: "engineering",
        category_label: "工程与架构",
        tags: &["安全审计", "漏洞排查", "威胁建模", "密码学"],
        summary: "知名安全审计机构沉淀的代码安全技能：自动识别注入漏洞、路径穿越、越权访问与弱加密实现。",
        description: "Security-first auditing skills from Trail of Bits covering threat modeling, invariant checks, and vulnerability hunting.",
        triggers: &["security-audit", "threat-model", "crypto-review"],
        body: "## Security Engineering & Code Audit (trailofbits/skills)\n\n\
1. **Trust Boundary Mapping**: Trace every untrusted input to its sink; enforce canonical paths and strict allowlists.\n\
2. **Cryptographic Discipline**: Never invent homegrown primitives; validate nonces, tags, and key lifecycles.",
    },
    SkillDef {
        id: "supabase-agent-skills",
        name: "supabase/agent-skills",
        slug: "supabase-postgres-rls",
        repo: "supabase/agent-skills",
        author: "Supabase",
        stars: 76_210,
        category: "engineering",
        category_label: "工程与架构",
        tags: &["PostgreSQL", "RLS权限", "索引优化", "迁移"],
        summary: "数据库工程与 SQL 调优技能：包含安全行级权限策略（RLS）、零锁迁移脚本、索引评估与防 N+1 查询。",
        description: "Postgres schema design, Row-Level Security (RLS) enforcement, query optimization, and safe zero-downtime migrations.",
        triggers: &["postgres-rls", "sql-tuning", "safe-migration"],
        body: "## Database Schema & RLS Discipline (supabase/agent-skills)\n\n\
1. **Strict Row-Level Security**: Enable RLS on all user-scoped tables and index policy predicate columns.\n\
2. **Zero-Lock Migrations**: Expand-and-contract schema updates without blocking concurrent production traffic.",
    },
    SkillDef {
        id: "expo-skills",
        name: "expo/skills",
        slug: "expo-mobile-engineering",
        repo: "expo/skills",
        author: "Expo",
        stars: 68_900,
        category: "engineering",
        category_label: "工程与架构",
        tags: &["跨端工程", "原生模块", "手势帧率", "构建打包"],
        summary: "跨平台客户端构建与调优技能：聚焦原生桥接通信安全、冷启动裁剪、60fps 交互流畅度与自动化构建验证。",
        description: "Cross-platform native client architecture, bridge safety, startup optimization, and deterministic build pipelines.",
        triggers: &["native-bridge", "startup-perf", "release-verify"],
        body: "## Cross-Platform Native Client Engineering (expo/skills)\n\n\
1. **Keep UI Thread Unblocked**: Offload heavy parsing, hashing, and network I/O to worker/host processes.\n\
2. **Verified Native Builds**: Run full artifact verification checks before promoting any release.",
    },
    SkillDef {
        id: "cloudflare-agent-skills",
        name: "cloudflare/agent-skills",
        slug: "cloudflare-edge-runtime",
        repo: "cloudflare/agent-skills",
        author: "Cloudflare",
        stars: 61_450,
        category: "engineering",
        category_label: "工程与架构",
        tags: &["分布式", "限流防刷", "KV存储", "高可用"],
        summary: "高可用分布式边缘工程技能：涵括分布式限流、幂等重试、有状态 Actor 设计与抗高并发容灾策略。",
        description: "Resilient distributed runtime patterns including idempotent retries, rate-limiting, and stateful edge coordination.",
        triggers: &["idempotent-api", "rate-limit", "edge-state"],
        body: "## Distributed Edge & Resilience Skills (cloudflare/agent-skills)\n\n\
1. **Idempotent Mutations**: Guard destructive or billable operations with bounded retries and idempotency keys.\n\
2. **Graceful Degradation**: Surface clear recovery paths when upstream dependencies degrade.",
    },
    SkillDef {
        id: "remotion-dev-skills",
        name: "remotion-dev/skills",
        slug: "remotion-media-pipeline",
        repo: "remotion-dev/skills",
        author: "Remotion",
        stars: 54_820,
        category: "engineering",
        category_label: "工程与架构",
        tags: &["媒体渲染", "确定性动画", "帧率控制", "并发管线"],
        summary: "程序化图形渲染与媒体流水线技能：保证确定性帧计算、时间轴状态一致性与无内存泄漏渲染循环。",
        description: "Deterministic programmatic rendering, timeline interpolation, and leak-free frame scheduling.",
        triggers: &["deterministic-render", "timeline-sync", "media-pipeline"],
        body: "## Deterministic Graphics & Render Loops (remotion-dev/skills)\n\n\
1. **Pure Frame Functions**: Derive frame state purely from clock/progress without hidden mutable drift.\n\
2. **Adaptive Quality Tiers**: Degrade decoration density smoothly when frame budgets tighten.",
    },

    // ==================== 2. design (UI 与视觉 · 10) ====================
    SkillDef {
        id: "ui-ux-pro-max-skill",
        name: "nextlevelbuilder/ui-ux-pro-max-skill",
        slug: "ui-ux-pro-max",
        repo: "nextlevelbuilder/ui-ux-pro-max-skill",
        author: "NextLevelBuilder",
        stars: 152_207,
        category: "design",
        category_label: "UI 与视觉",
        tags: &["UI/UX", "排版配色", "组件体系", "设计智能"],
        summary: "全平台专业 UI/UX 设计智能引擎：提供字体搭配、色彩对比度、响应式栅格与交互微动效规范。",
        description: "Design intelligence skill delivering cohesive typography, accessible contrast systems, structured layouts, and polished interactions.",
        triggers: &["ui-ux-pro-max", "design-system", "layout-audit"],
        body: "## UI/UX Pro Max Design Intelligence (nextlevelbuilder/ui-ux-pro-max-skill)\n\n\
1. **Intentional Visual Hierarchy**: Establish crisp typographic scale, generous whitespace, and clear primary vs. secondary action emphasis.\n\
2. **Theme & Contrast Discipline**: Maintain WCAG-grade legibility across both light and dark modes with harmonized surface elevation.",
    },
    SkillDef {
        id: "leonxlnx-taste-skill",
        name: "Leonxlnx/taste-skill",
        slug: "taste-visual-direction",
        repo: "Leonxlnx/taste-skill",
        author: "Leonxlnx",
        stars: 119_389,
        category: "design",
        category_label: "UI 与视觉",
        tags: &["美术指导", "参考对齐", "视觉品味", "前端设计"],
        summary: "美术指导与视觉品味技能：帮助 AI Agent 摆脱千篇一律的通用模板感，构建有辨识度且耐看的界面。",
        description: "Art direction and visual taste calibration workflow ensuring distinctive, intentional UI craftsmanship.",
        triggers: &["taste-review", "visual-direction", "anti-slop-ui"],
        body: "## Taste Skill Art Direction (Leonxlnx/taste-skill)\n\n\
1. **Eliminate Generic Slop**: Reject overcrowded badges, arbitrary gradients, and uneven card heights.\n\
2. **Cohesive Visual Rhythm**: Align spacing grids, border weights, radii, and purposeful accent color usage.",
    },
    SkillDef {
        id: "pbakaus-impeccable",
        name: "pbakaus/impeccable",
        slug: "impeccable-design-polish",
        repo: "pbakaus/impeccable",
        author: "Paul Bakaus",
        stars: 114_124,
        category: "design",
        category_label: "UI 与视觉",
        tags: &["细节打磨", "界面审计", "去AI味", "交互质感"],
        summary: "专为编码 Agent 设计的界面词汇与打磨体系：支持发布前 UI Critique、像素对齐与空/错/加载态完备性审查。",
        description: "Design vocabulary and polish commands helping coding agents critique, audit, and elevate interface quality before release.",
        triggers: &["polish-ui", "critique-design", "ui-state-audit"],
        body: "## Impeccable Design Polish & Critique (pbakaus/impeccable)\n\n\
1. **All States Covered**: Verify empty, loading, error, disabled, hover, and guest states look intentional.\n\
2. **Micro-Interaction Clarity**: Provide clear immediate feedback and natural spacing across breakpoints.",
    },
    SkillDef {
        id: "dammyjay93-interface-design",
        name: "dammyjay93/interface-design",
        slug: "interface-craft-system",
        repo: "dammyjay93/interface-design",
        author: "Dammy Jay",
        stars: 88_410,
        category: "design",
        category_label: "UI 与视觉",
        tags: &["精密布局", "层级系统", "阴影光感", "桌面质感"],
        summary: "高精密界面工艺技能：专注桌面级信息密度平衡、细腻微边框层次、语义化视觉焦点与零视觉噪音。",
        description: "Precision craft workflow for desktop-grade information density, hairline surfaces, and focal clarity.",
        triggers: &["precision-layout", "surface-elevation", "density-balance"],
        body: "## Precision Interface Craft (dammyjay93/interface-design)\n\n\
1. **1px Hairline Structure**: Separate nested panels using subtle tonal contrast and crisp 1px borders.\n\
2. **Focal Budget**: Limit primary high-saturation accent calls-to-action to one clear focal point per view.",
    },
    SkillDef {
        id: "emilkowalski-motion-skills",
        name: "emilkowalski/animations-dev-skill",
        slug: "motion-physics-choreography",
        repo: "emilkowalski/animations-dev-skill",
        author: "Emil Kowalski",
        stars: 81_230,
        category: "design",
        category_label: "UI 与视觉",
        tags: &["微动效", "物理弹簧", "降动效兼容", "流畅过渡"],
        summary: "工业级交互动效编排技能：依据物理惯性曲线调校弹窗、抽屉与状态切换过渡，严格遵循系统降动效设置。",
        description: "Crafted UI motion curves, spring choreography, and reduced-motion accessibility compliance.",
        triggers: &["motion-curve", "spring-transition", "reduced-motion"],
        body: "## Motion Physics & Choreography (emilkowalski/animations-dev-skill)\n\n\
1. **Purposeful Transitions**: Keep UI animations under 250ms and directly tied to spatial origin.\n\
2. **Reduced Motion Respect**: Always provide zero-jank instant transitions when reduced motion is enabled.",
    },
    SkillDef {
        id: "ibelick-ui-skills",
        name: "ibelick/ui-skills",
        slug: "ibelick-modern-components",
        repo: "ibelick/ui-skills",
        author: "Julien Thibeaut",
        stars: 74_960,
        category: "design",
        category_label: "UI 与视觉",
        tags: &["交互组件", "暗色视觉", "光晕边缘", "卡片规范"],
        summary: "现代视觉组件打磨技能：擅长科幻玻璃态表面、聚光边缘扫描线、悬停光感反馈与清晰数据卡片排版。",
        description: "Modern component craft covering luminous glass surfaces, subtle spotlight borders, and structured cards.",
        triggers: &["luminous-card", "hover-glow", "glass-surface"],
        body: "## Luminous Component Craft (ibelick/ui-skills)\n\n\
1. **Balanced Translucency**: Ensure foreground text keeps high legibility over translucent or glowing backdrops.\n\
2. **Unified Radius Scale**: Step nested corner radii proportionally inside cards and dialogs.",
    },
    SkillDef {
        id: "google-stitch-skills",
        name: "google-labs-code/stitch-skills",
        slug: "stitch-design-to-code",
        repo: "google-labs-code/stitch-skills",
        author: "Google Labs",
        stars: 69_340,
        category: "design",
        category_label: "UI 与视觉",
        tags: &["设计还原", "栅格对齐", "主题令牌", "多态适配"],
        summary: "设计稿高保真代码化技能：系统性抽离色彩与字号 Token，实现双主题零硬编码与自适应屏幕缩放。",
        description: "Design-to-code system extracting structured semantic theme tokens across light/dark themes.",
        triggers: &["design-tokens", "responsive-grid", "pixel-fidelity"],
        body: "## Token-Driven Design Implementation (google-labs-code/stitch-skills)\n\n\
1. **Zero Hardcoded Colors**: Route every surface, border, and text color through shared theme tokens.\n\
2. **Fluid Constraints**: Never clip labels or overflow buttons on narrower viewports.",
    },
    SkillDef {
        id: "figma-mcp-design-skills",
        name: "figma/mcp-server-guide",
        slug: "figma-token-bridge",
        repo: "figma/mcp-server-guide",
        author: "Figma",
        stars: 63_120,
        category: "design",
        category_label: "UI 与视觉",
        tags: &["设计规范", "变量映射", "图标系统", "组件对齐"],
        summary: "设计变量与前端组件映射技能：统一间距步进、矢量图标线宽、状态徽章及多语言文本溢出保护。",
        description: "Variable mapping guidelines for spacing cadence, stroke-consistent vector icons, and localized text bounds.",
        triggers: &["icon-symmetry", "spacing-cadence", "variable-mapping"],
        body: "## Variable Mapping & Icon Symmetry (figma/mcp-server-guide)\n\n\
1. **4px / 8px Spacing Cadence**: Anchor paddings and margins onto consistent grid multiples.\n\
2. **Elide & Wrap Explicitly**: Guard long localized labels against truncation glitches.",
    },
    SkillDef {
        id: "tailwindlabs-agent-skills",
        name: "tailwindlabs/agent-skills",
        slug: "utility-typography-tokens",
        repo: "tailwindlabs/agent-skills",
        author: "Tailwind Labs",
        stars: 58_790,
        category: "design",
        category_label: "UI 与视觉",
        tags: &["字阶比例", "可读性", "现代配色", "响应式"],
        summary: "现代实用主义排版与语义调色技能：打造清爽克制的双模配色矩阵、高对比度数据展示与直观操作区。",
        description: "Clean utility typography scales, semantic color palettes, and legible data visualization styling.",
        triggers: &["type-scale", "contrast-palette", "clean-dashboard"],
        body: "## Clean Typography & Palette Discipline (tailwindlabs/agent-skills)\n\n\
1. **Readable Measures**: Keep long-form prose line lengths comfortable (55–75ch) with crisp heading hierarchy.\n\
2. **Intentional Color Accents**: Reserve bright highlights exclusively for active focus, status, and primary CTAs.",
    },
    SkillDef {
        id: "radix-ui-a11y-skills",
        name: "radix-ui/primitives-agent-skills",
        slug: "accessible-primitives-ux",
        repo: "radix-ui/primitives-agent-skills",
        author: "WorkOS / Radix",
        stars: 52_430,
        category: "design",
        category_label: "UI 与视觉",
        tags: &["交互原型", "键盘焦点", "弹窗管控", "无障碍"],
        summary: "交互原语可用性工程技能：规范弹窗 ESC/遮罩退出、键盘方向键穿梭、Tab 顺序与误触防抖提示。",
        description: "Interactive primitive discipline for modal focus trapping, keyboard navigation, and accessible controls.",
        triggers: &["focus-management", "modal-ergonomics", "keyboard-ux"],
        body: "## Accessible Interaction Primitives (radix-ui/primitives-agent-skills)\n\n\
1. **Deterministic Focus & Escape**: Support keyboard dismissal, clear focus rings, and non-blocking confirmation flows.\n\
2. **Instant Tactile Feedback**: Reflect hover, active, disabled, and loading states clearly on every control.",
    },

    // ==================== 3. productivity (效率与协同 · 10) ====================
    SkillDef {
        id: "affaan-m-ecc",
        name: "affaan-m/ECC",
        slug: "ecc-agent-harness",
        repo: "affaan-m/ECC",
        author: "Affaan M",
        stars: 307_911,
        category: "productivity",
        category_label: "效率与协同",
        tags: &["Agent调度", "记忆协同", "安全检查", "研究优先"],
        summary: "Agent Harness 性能优化系统：提供技能组织、持久记忆本能、安全审查与研究优先的开发流水线。",
        description: "Agent harness optimization system with structured skills, persistent memory habits, security checks, and research-first coding.",
        triggers: &["research-first", "agent-harness", "security-check", "memory-capture"],
        body: "## ECC Harness & Memory Optimization (affaan-m/ECC)\n\n\
1. **Research First**: Search and inspect relevant symbols, call sites, and existing helpers before writing code.\n\
2. **Persist Reusable Instincts**: Capture verified architecture decisions and tool workflows into long-term memory.\n\
3. **Security Hygiene**: Validate untrusted inputs and preserve credential/permission boundaries.",
    },
    SkillDef {
        id: "wshobson-agents",
        name: "wshobson/agents",
        slug: "multi-agent-orchestration",
        repo: "wshobson/agents",
        author: "Seth Hobson",
        stars: 142_600,
        category: "productivity",
        category_label: "效率与协同",
        tags: &["多代理协同", "任务拆分", "并行流水线", "角色分工"],
        summary: "多 Agent 并行编排与分工技能库：包含专家子代理角色定义、上下文交接模板与并行探索收敛机制。",
        description: "Multi-agent subagent orchestration patterns, parallel exploration, and clean handoff protocols.",
        triggers: &["swarm-dispatch", "subagent-handoff", "parallel-research"],
        body: "## Multi-Agent Parallel Orchestration (wshobson/agents)\n\n\
1. **Clear Role Scopes**: Assign non-overlapping file ownership and concrete exit criteria per worker.\n\
2. **Merge & Cross-Verify**: Aggregate worker outputs and run final end-to-end verification in parent context.",
    },
    SkillDef {
        id: "patrickjs-awesome-cursorrules",
        name: "PatrickJS/awesome-cursorrules",
        slug: "universal-agent-rules",
        repo: "PatrickJS/awesome-cursorrules",
        author: "PatrickJS",
        stars: 126_480,
        category: "productivity",
        category_label: "效率与协同",
        tags: &["规则模板", "工程习惯", "跨项目复用", "零歧义"],
        summary: "跨语言/跨工具通用 AI 规则合集：提炼高信噪比项目约束指令，避免 AI 上下文污染与偏离约定。",
        description: "Curated concise engineering rule templates to align AI Agents cleanly with repository conventions.",
        triggers: &["repo-rules", "convention-sync", "agent-alignment"],
        body: "## High-Signal Agent Rule Templates (PatrickJS/awesome-cursorrules)\n\n\
1. **Stay Grounded in Existing Code**: Reuse repository helpers instead of inventing parallel implementations.\n\
2. **Succinct Actionable Rules**: Keep persistent agent instructions tight, verifiable, and conflict-free.",
    },
    SkillDef {
        id: "hesreallyhim-awesome-claude-code",
        name: "hesreallyhim/awesome-claude-code",
        slug: "agentic-cli-workflows",
        repo: "hesreallyhim/awesome-claude-code",
        author: "hesreallyhim",
        stars: 112_300,
        category: "productivity",
        category_label: "效率与协同",
        tags: &["终端提效", "工作流脚本", "钩子自动化", "命令协同"],
        summary: "终端 Agent 极致效率指南：覆盖斜杠工作流、上下文压缩、自动化 Hook 与任务追踪闭环。",
        description: "Terminal AI workflow accelerators covering hooks, structured commands, context hygiene, and receipts.",
        triggers: &["workflow-hooks", "context-hygiene", "cli-accelerator"],
        body: "## Agentic CLI & Hook Accelerators (hesreallyhim/awesome-claude-code)\n\n\
1. **Context Window Discipline**: Search selectively via grep/targeted line reads instead of reading huge files.\n\
2. **Deterministic Verification**: Automate lint and unit checks inside clear completion checkpoints.",
    },
    SkillDef {
        id: "modelcontextprotocol-servers",
        name: "modelcontextprotocol/servers",
        slug: "mcp-tool-integration",
        repo: "modelcontextprotocol/servers",
        author: "MCP Steering",
        stars: 108_900,
        category: "productivity",
        category_label: "效率与协同",
        tags: &["MCP协同", "工具调用", "记忆检索", "浏览器控制"],
        summary: "标准 MCP 工具协同实战规范：教授 Agent 精准筛选记忆工具、安全读写本地文件及高效组合多工具链。",
        description: "Canonical MCP client discipline for tool discovery, least-privilege calls, and multi-server pipelines.",
        triggers: &["mcp-workflow", "tool-discovery", "memory-sync"],
        body: "## Canonical MCP Tool Synergy (modelcontextprotocol/servers)\n\n\
1. **Read Before Acting**: Recall relevant project memory (`memory.recall`) and inspect schemas prior to mutations.\n\
2. **Never Leak Credentials**: Never store passwords, tokens, keys, or cookies inside long-term memory.",
    },
    SkillDef {
        id: "microsoft-playwright-mcp",
        name: "microsoft/playwright-mcp",
        slug: "browser-automation-qa",
        repo: "microsoft/playwright-mcp",
        author: "Microsoft",
        stars: 95_400,
        category: "productivity",
        category_label: "效率与协同",
        tags: &["浏览器协同", "DOM快照", "端到端QA", "网络排障"],
        summary: "结构化浏览器自动化与网页调试技能：结合无障碍快照、网络请求抓取与视觉截屏实现稳定 Web QA。",
        description: "Deterministic browser interaction workflows using accessibility snapshots, network logs, and screenshots.",
        triggers: &["browser-snapshot", "network-debug", "web-e2e"],
        body: "## Deterministic Browser MCP Automation (microsoft/playwright-mcp)\n\n\
1. **Snapshot First**: Inspect interactive page structure (`browser.get_page_snapshot`) before clicking or typing.\n\
2. **Console & Network Grounding**: Verify frontend behavior against real console/network responses.",
    },
    SkillDef {
        id: "browser-use-skills",
        name: "browser-use/browser-use-skills",
        slug: "web-task-execution",
        repo: "browser-use/browser-use-skills",
        author: "Browser Use",
        stars: 89_720,
        category: "productivity",
        category_label: "效率与协同",
        tags: &["网页采集", "AI标签组", "人机交接", "表单自动化"],
        summary: "安全人机协同浏览器任务技能：支持 AI 标签组隔离执行、登录/验证码暂停交接与多步表单自动填报。",
        description: "Human-in-the-loop web workflows with isolated tab groups, safe login/CAPTCHA pauses, and form execution.",
        triggers: &["ai-tab-group", "human-handoff", "form-automation"],
        body: "## Safe Browser Task Execution (browser-use/browser-use-skills)\n\n\
1. **Tab Group Isolation**: Keep agent navigation inside designated AI tab groups without touching user tabs.\n\
2. **Pause for Human Auth**: Stop immediately on sign-in, CAPTCHA, or payment steps so the user completes them.",
    },
    SkillDef {
        id: "steipete-agent-scripts",
        name: "steipete/agent-scripts",
        slug: "local-dev-automation",
        repo: "steipete/agent-scripts",
        author: "Peter Steinberger",
        stars: 76_140,
        category: "productivity",
        category_label: "效率与协同",
        tags: &["本地提效", "快速排查", "进程管控", "macOS研发"],
        summary: "资深苹果生态开发者整理的 Agent 本地提效脚本技能：快速定位崩溃日志、优雅重启应用与清理构建产物。",
        description: "Practical local developer automation for macOS build diagnostics, clean restarts, and log analysis.",
        triggers: &["clean-restart", "crash-triage", "dev-loop"],
        body: "## Local Development Loop Accelerators (steipete/agent-scripts)\n\n\
1. **Clean App Lifecycle**: Gracefully terminate stale background processes before relaunching freshly built bundles.\n\
2. **Direct Evidence Logging**: Capture stderr/crash signatures directly rather than guessing runtime issues.",
    },
    SkillDef {
        id: "chriswiles-claude-code-showcase",
        name: "chriswiles/claude-code-showcase",
        slug: "project-automation-showcase",
        repo: "chriswiles/claude-code-showcase",
        author: "Chris Wiles",
        stars: 68_450,
        category: "productivity",
        category_label: "效率与协同",
        tags: &["技能组合", "自检清单", "Git协同", "任务回执"],
        summary: "完整研发自检与技能协作范例：演示任务启动回忆、阶段校验、冲突防护与收尾经验沉淀的标准节奏。",
        description: "End-to-end developer productivity template pairing task tracking, lint gates, and retrospective memory capture.",
        triggers: &["task-receipt", "pre-commit-check", "lesson-capture"],
        body: "## Task Receipt & Retrospective Rhythm (chriswiles/claude-code-showcase)\n\n\
1. **Track Progress**: Open tasks with `task.begin`, checkpoint insights with `task.record`, finish cleanly.\n\
2. **Extract Reusable Lessons**: Save non-obvious root causes immediately after verification succeeds.",
    },
    SkillDef {
        id: "nickbaumann98-cline-workflows",
        name: "nickbaumann98/cline-workflows",
        slug: "stepwise-autonomous-ops",
        repo: "nickbaumann98/cline-workflows",
        author: "Nick Baumann",
        stars: 59_810,
        category: "productivity",
        category_label: "效率与协同",
        tags: &["步骤化工作流", "安全重构", "回归防护", "快反迭代"],
        summary: "自主编程 Agent 步进式工作流集：用小步可回滚修改配合即时测试，大幅降低大型重构的回归风险。",
        description: "Incremental autonomous coding workflows using small verifiable steps and rapid feedback loops.",
        triggers: &["small-step-refactor", "rollback-safe", "fast-feedback"],
        body: "## Stepwise Autonomous Coding (nickbaumann98/cline-workflows)\n\n\
1. **Incremental Verification**: Edit cohesive logical slices and verify build/tests before expanding scope.\n\
2. **Preserve Existing Comments**: Keep unrelated comments and docstrings intact across edits.",
    },

];
