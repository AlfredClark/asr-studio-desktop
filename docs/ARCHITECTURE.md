# ARCHITECTURE.md — 架构、结构与设计不变量

> 按需文档：放新文件、判断分层归属、动配置 / 崩溃兜底 / 国际化数据流 / 初始化逻辑之前读本文件。
> `AGENTS.md` 只保留常驻规则结论，本文件承载结构细节与「为什么」。
> 版本唯一来源是 `package.json`（前端）与 `src-tauri/Cargo.toml`（后端）；生成代码必须使用这两个文件实际声明版本对应的 API，禁止自行升级 / 降级依赖。

---

## 技术栈与关键约定

- **前端框架：** SvelteKit + Svelte，SPA 模式（`adapter-static` + `fallback: index.html`，`ssr = false`）。
- **UI / 样式：** shadcn-svelte（nova / neutral）+ Tailwind CSS v4（`@tailwindcss/vite` + `tailwind-merge` / `tailwind-variants` / `tw-animate-css`）；图标 `@lucide/svelte`，字体 `@fontsource-variable/geist`；主题经 `mode-watcher` + `layout.css` 的 `.dark` 变体；配色经 `themes.css` 的 `[data-color-theme]` 11 套配色主题（10 命名加默认 `neutral` 回落，暗色须用 `:root.dark[data-color-theme]` 显式组合）；`cn()` 合并类名。
- **前端插件：** `@tauri-apps/api` + `@tauri-apps/plugin-log`（日志上报）/ `@tauri-apps/plugin-opener` / `@tauri-apps/plugin-deep-link` / `tauri-plugin-system-fonts-api`（系统字体探测）。
- **前后端契约：** tauri-specta + `specta` / `specta-typescript`；Rust 侧 `#[tauri::command]` 经 `collect_commands!` 导出类型（tauri-specta rc.30 起不再需要 `#[specta::specta]`），生成物 `src/libs/commands/bindings.ts`（禁手改，但需要提交）。
- **国际化：** 前端 Paraglide（策略 `localStorage` + `baseLocale`，CLI 为 `@inlang/cli`）；后端 rust-i18n（`src-tauri/locales/*.yml`，`fallback = "en"`）。
- **后端：** Tauri v2 + Rust（`edition = "2024"`，工具链由 `rust-toolchain.toml` 锁定，`tauri-build` 构建脚本）。
- **后端插件：** `opener` / `store` / `log` / `os` / `updater` / `autostart` / `window-state` / `system-fonts` / `single-instance` / `deep-link` / `clipboard-manager`——依次对应外部打开、持久化（`config.json` 存 `locale`）、日志、系统语言与平台信息采集（`tauri-plugin-os` 仅作 Rust 库使用）、自动更新 / 开机自启 / 窗口状态（仅非移动端启用）、系统字体探测（`plugins/system_fonts.rs`）、单实例（二次启动聚焦 + 深链参数转发，仅桌面端）、深链协议（`plugins.deep-link.desktop.schemes`）、剪贴板（文本 + 图片快照，文件列表 / HTML 等格式不支持恢复）。
- **后端支撑：** `serde` / `serde_json` + `chrono`（UTC 时间）+ `log` 门面 + `thiserror` / `anyhow`（统一错误 `CommandError` / `CommandResult`）。
- **构建 / 质量：** Vite（固定端口 `1420`）+ `svelte-check` 严格 TS 检查 + ESLint / Prettier + vitest；包管理器 `pnpm`（`engines.node >= 26`）；`pnpm-lock.yaml` 与 `Cargo.lock` 均提交。
- **部署：** GitHub Actions + Tauri bundler；入口 `.github/workflows/ci.yml`（质量门禁）、`release.yml`（打包发布）。

**版本查询命令：**

```bash
node -v && pnpm -v && cat package.json | grep -A 30 '"dependencies"'
rustc --version && cat rust-toolchain.toml && cat src-tauri/Cargo.toml | grep -A 20 '\[dependencies\]'
```

---

## 目录结构（全量）

> 目录职责边界：只在对应目录做对应事，禁止跨层乱放。

```text
asr-studio-desktop/
├── src/                            # 前端：SvelteKit 单页应用（adapter-static + fallback: index.html）
│   ├── app.html                    # HTML 外壳，SvelteKit 在此注入脚本与样式
│   ├── assets/                     # 需要经构建处理的资源（别名 #assets，见 package.json 的 imports 字段），icons/ 下为内联图标（app-icon / github-icon / svelte-icon / tauri-icon / vite-icon）
│   ├── routes/                     # 页面与全局样式
│   │   ├── +layout.svelte          # 根布局：仅注入全局样式并透传页面；主窗口全局副作用下沉到 (main)/+layout.svelte
│   │   ├── +layout.ts              # ssr = false（SPA 模式）；配置水合不在 load()（invoke 接不进 event.fetch），见 (main)/+layout.svelte 挂载期后台水合
│   │   ├── (main)/                 # 分组路由（括号不进 URL）：常规页面分组，独享布局容器
│   │   │   ├── +layout.svelte      # 主窗口壳层：外观对齐 + ModeWatcher + ErrorBoundary + Toaster + 关闭确认 + 配置水合 + 深链/快捷键订阅 + 兜底指示，LayoutContainer 包裹常规页面
│   │   │   ├── +page.svelte        # 工作台首页：无就绪模型时三步引导，否则状态卡 + 最近识别
│   │   │   ├── _components/        # 分组共享：首页状态卡与引导步骤（home-status-card / home-onboarding-step）
│   │   │   ├── about/              # 关于页（应用 / 项目 / 平台分组 + 更新面板；页面组件在 `_components/`）
│   │   │   ├── directives/         # 指令页（左列表右详情 + 触发词 / 按键 / 确认三步编辑器；104 布局注册表见 `libs/directives/`；`_components/` 含编辑器容器 + trigger/operation/review 步骤 + form helper）
│   │   │   ├── lexicon/            # 词库页（左分组右词条 + 批量操作；`_components/` 含 entry-table 编排 + toolbar/row 子组件）
│   │   │   ├── models/             # 模型页（下载 / 校验 / 删除；页面组件在 `_components/`）
│   │   │   ├── service/            # 服务页（启停 / 录制测试 / 输出设置；`_components/` 含 control-panel 容器组合 + status/engine/output/shortcut/text 区块）
│   │   │   └── settings/           # 完整设置页（通用 / 外观 / 浮窗 / 服务 / 快捷键五分组；`_components/` 含 indicator-settings 容器 + switch/style 区块 + model helper）
│   │   ├── indicator/              # 独立悬浮指示窗页面（/indicator）：只读轮询指示快照并渲染 HUD，不挂载主窗口副作用
│   │   └── layout.css              # Tailwind v4 入口与 shadcn-svelte 主题令牌（含 .dark 暗色变体、--app-font-* 外观变量与 HUD 固定令牌）
│   │   └── themes.css              # 配色主题令牌（鲜艳系 7 色 + 暗色美学 3 色的浅色 + :root.dark 暗色块，neutral 回落 layout.css）
│   ├── components/
│   │   ├── common/                 # 跨页共享的手写组件（error-boundary.svelte 全局渲染兜底，card-section/row.svelte 通用卡片分组与行，confirm-dialog.svelte 通用确认弹窗，recognition-record-item.svelte 识别记录行，recording-indicator-pill.svelte 录制/识别 HUD 胶囊，shortcut-record-row.svelte 快捷键录制行）
│   │   ├── layout/                 # 布局子系统：layout-container.svelte 容器 + tabs（标题栏/标签栏/内容/底边）、sidebar（侧边栏 + 标题栏/内容/底边）与 dashboard（可收起左侧导航 + 标题栏/内容/底边）实现，recording-indicator-fallback.svelte 主窗口兜底指示；新增布局需在 libs/hooks/appearance.svelte.ts 中映射
│   │   │   └── parts/              # 布局配套部件（title-bar / nav-tabs-bar / side-nav-bar / dashboard-nav-bar / copyright）
│   │   └── shadcn-svelte/          # CLI 生成的 UI 组件（nova / neutral / lucide），新增走 CLI 添加，勿手动重组
│   ├── tests/                      # 前端测试集中目录，按源路径镜像：unit/ 纯逻辑（node）+ component/ 组件（jsdom）；大套件按场景拆分，共享 mock / 工厂放非 *.test.ts fixture
│   └── libs/
│       ├── commands/               # tauri-specta 契约链（bindings.ts 生成物 + 链式 API 封装）
│       ├── directives/             # 按键注册表（key-registry.ts：104 布局 / 跨行摆位 / 平台可用性，前端注册表范例）
│       ├── i18n/                   # Paraglide：messages/ 文案、project.inlang/ 配置、paraglide/ 生成物、locale.svelte.ts 语言响应式桥
│       ├── navigation/             # 导航等应用级注册表（nav-tabs.ts：路径 / 图标 / 顺序，顶部标签栏与侧边栏导航同源）
│       ├── utils/                  # 前端通用工具（shadcn-svelte.ts 的 cn()、format.ts 字节格式化、shortcut.ts 快捷键录制、window-controls.ts、toast.ts、opener.ts）
│       └── hooks/                  # 前端共享状态（统一经 #libs/hooks 引用）：appearance.svelte.ts（布局注册表 + 字体偏好）、config.svelte.ts（后端配置内存态）、directives.svelte.ts（指令表）、indicator.svelte.ts（指示快照自适应轮询）、lexicon.svelte.ts（词库门面 + lexicon-view.ts）、service.svelte.ts（服务门面，拆分 service-{state,actions,selection,history,triggers}）、models.svelte.ts（模型）、updater.svelte.ts（更新状态）、is-mobile.svelte.ts（响应式断点）、deep-link.svelte.ts（三路深链入口）、dashboard.svelte.ts（仪表盘侧栏折叠偏好）、foreground-io.ts / shortcut-coordinator.ts
├── src-tauri/                      # 后端：Rust（edition 2024）
│   ├── src/
│   │   ├── main.rs                 # 二进制入口，仅转发到 lib::run()
│   │   ├── lib.rs                  # 串联插件注册 → 命令处理器 → 核心初始化
│   │   ├── commands/               # 命令封装层：薄封装 + collect_commands! 注册
│   │   ├── cores/                  # 通用能力与跨层共享类型（config（types/{enums,defaults,model} + tests/ 主题子模块）/ locale / directives / lexicon / deep_link / foreground_io / pinyin_* / shortcut / specta / supervised_child / system / tray / types / updater；不得依赖 features）
│   │   ├── features/               # 具体业务功能（asr / audio / directives / external（门面 + args/server/ws）/ focus / indicator / lexicon / models / number_conversion / output / tray；可用 Tauri 运行时，只能依赖 cores）
│   │   └── plugins/                # 各 Tauri 插件的初始化（log / store / opener / updater / autostart / window-state / system-fonts / single-instance / deep-link / clipboard）
│   ├── locales/                    # rust-i18n 后端文案（按功能分文件，一文件一命名空间：当前 tray.yml 的 tray.*，单文件可内含多 locale 的 en/zh-CN 双写）
│   ├── app-icon.svg                # 应用图标源（推荐正方形透明底 SVG，标称尺寸任意；PNG 备选 ≥1024；`pnpm tauri:icon` 的输入，换图标时替换本文件）
│   ├── capabilities/               # 权限配置（default.json / plugins.json），外部 URL 需同步更新
│   ├── icons/                      # 应用图标（由 pnpm tauri:icon 生成）
│   ├── build.rs                    # tauri-build 构建脚本
│   ├── tauri.conf.json             # 窗口 / CSP / 打包目标 / updater 配置
│   └── Cargo.toml                  # 后端依赖与 crate 元信息
├── docs/                           # ARCHITECTURE.md（本文件）、WORKFLOW.md（命令与流程）、README_en.md（英文版）
├── static/                         # 原样拷贝到产物根目录的资源（favicon.png）
├── .github/workflows/              # ci.yml（质量门禁）、release.yml（打包发布）
├── Cargo.toml                      # 虚拟工作区 + 全局 lints / profile
├── package.json                    # 脚本、前端依赖与路径别名（imports 字段）
├── vite.config.ts                  # Vite + SvelteKit 3 配置（adapter / preprocess 在此）+ Tailwind + Paraglide 插件，固定端口 1420
├── vitest.config.ts                # 单元测试配置（复用 sveltekit() 插件；别名由 package.json imports 提供）
├── tsconfig.json                   # 继承 $app/tsconfig 与 tsconfig.aliases.json，TS 严格检查选项
├── tsconfig.aliases.json           # # 别名的 TS 侧镜像（权威在 package.json imports；check:sync 校验一致）
└── AGENTS.md                       # 常驻开发规范（自动加载入口）
```

---

## 分层与依赖方向

```text
Svelte 组件 → libs/commands（链式 API）→ commands/（Rust 薄封装）→ features/（业务）· cores/（共享能力）
```

- 禁止反向调用与跨层跳跃：组件裸 `invoke`、命令层写业务逻辑都属违规。
- 纯前端 UI 偏好（布局 / 字体等外观偏好走 `localStorage`）是有意例外，不经 commands 链。
- `libs/utils/` 只放不含业务 / 应用知识的通用工具（`cn()` / `toast` / `window-controls`）；注册表类（路径、图标、顺序等应用知识）放 `libs/<领域>/`，如导航注册表在 `libs/navigation/`。后端通用能力一律进 `cores/`，不另设 `utils/`。
- 页面专有组件放所属路由的 `_components/`（页面内相对导入）；仅跨页共享的手写组件放 `components/common/`。
- 布局子系统（`components/layout/`）新增布局类型时，必须在 `libs/hooks/appearance.svelte.ts` 的注册表映射中登记。

---

## 路径别名与配置唯一来源

- 路径别名（`#assets` / `#components` / `#libs`）唯一来源是 `package.json` 的 `imports` 字段（Node subpath imports，Vite / Vitest 原生解析）；TS 检查器（tsc / svelte-check）读 `tsconfig.aliases.json` 的只读镜像 `paths`（TS 对 imports 映射目标按 Node 语义不做隐式扩展名补全），由 `scripts/check-version-sync.ts` 在 `pnpm check` 中校验一致；不写入 `vite.config.ts`（SvelteKit 已弃用 `kit.alias`，勿再启用）。
- `components.json` 的 `aliases.*` 必须与别名表写法一致（`aliases.hooks` 即 `#libs/hooks`）——CLI 生成的组件按其值发 import，改别名时两处同步，避免漂移。
- Paraglide 编译选项唯一来源是 `src/libs/i18n/project.inlang/paraglide.config.ts`（CLI 与 vite 插件都读它），禁止往 `package.json` / `vite.config.ts` 各写一份。
- 新增外部 URL 必须同步更新 `capabilities/*.json` 与 `tauri.conf.json` 的 CSP（`updater` 下载端点由 Rust 侧发起，不受 WebView CSP 约束，无需同步 CSP）。

---

## 模块与测试拆分约定

### 前端大组件

- 按「容器 + 子区块 + 纯逻辑 helper」拆分：父组件保留跨步骤 / 跨区块共享的草稿状态、校验、保存与编排；子区块只通过 props 与回调读写，不复制父级 `$state`，也不直接改 props。
- 纯函数、常量、选项与错误类型放同目录的 `*-form.ts` / `*-model.ts`（如 `directive-editor-form.ts`、`indicator-settings-model.ts`）；页面专有组件仍放所属路由 `_components/`。
- 拆分不得改变现有 `aria-label`、错误展示、禁用条件、配置键、落盘枚举值、控件顺序与测试选择器；示例：`directive-editor-dialog` 拆为 trigger / operation / review 三步，`indicator-settings` 拆为 switch / style 区块，`control-panel` 拆为 status / engine / output / shortcut / text 区块，`entry-table` 拆为 toolbar / row 子组件。

### 后端大模块

- 大文件采用门面 + 子目录：`foo.rs` 保留模块文档、文件级 `cfg`（如 `external.rs` 的桌面端 `cfg`）、`mod` 声明与 `pub use` 重导出，子模块放 `foo/` 下，保持 `features::<name>::*` / `cores::<name>::*` 公开路径不变。
- `features/external.rs` 拆为 `external/{args,server,ws}.rs`：参数组装、进程就绪与端口预检、WebSocket 协议与超时各自独立；公开类型与常量仍由门面导出。
- `cores/config/types.rs` 为门面重导出，`types/enums.rs` 放枚举与 `impl`，`types/defaults.rs` 放边界常量 / 默认值 / 归一化，`types/model.rs` 放 `Config` / `ConfigPatch` / `Default` 并通过 `super::super::schema` 引用 `de_*`；不得改动 serde 字段顺序与属性。

### 测试拆分

- Rust 大测试拆 `tests/mod.rs` + 主题子模块（配置测试为 `defaults_patch` / `indicator_cache` / `keys_serialization` / `migration` / `effects`），共享导入放 `mod.rs`，子模块 `use super::*`；只移动测试与共享 helper，不改断言。
- 前端大测试按场景 / 主题拆多个 `.test.ts` / `.component.test.ts` 文件，保持原有用例标题、断言与选择器；共享 mock 对象、工厂与状态重置放非 `*.test.ts` fixture（如 `fixtures/service-test-fixtures.ts`、`page-fixture.ts`）。
- Vitest 的 `vi.mock` 会被提升到文件顶部：工厂使用 async + 动态 `import()` 读取 fixture，避免直接引用顶层绑定触发 TDZ；每个测试文件在 `beforeEach` 重置共享 mock / 状态。
- 拆分不减少测试数量与覆盖；最终仍须执行 `pnpm format` + `pnpm validate`。

---

## 设计不变量与原因

> 以下约束由历史 bug 得出（多为「静默失败」类），改动相关代码前先读「原因」，不要按直觉简化。

### 配置（`cores/config.rs`）

- `CURRENT_SCHEMA_VERSION` 与应用大版本对齐，仅大版本发布时递增并同步 `MIGRATIONS` 迁移链；同一大版本内调整配置结构不递增 schema。
- 配置写锁三入口：`update` / `save_locale` / `migrate`（内部函数不加锁）；新增写入路径必须走其一。
- `config.json` 由配置专用序列化器按 `CONFIG_KEY_ORDER` 分类顺序落盘，未知键按字母序置尾；新增配置键必须同步该清单（单测校验）。
- `update` 内幂等 `migrate`；存储不可用直接失败（不基于回落默认值决策）；自启落盘失败回滚操作系统状态。

### 崩溃边界（`cores/system.rs` + `components/common/error-boundary.svelte`）

- 前端 `ErrorBoundary`：经 `@tauri-apps/plugin-log` 上报，堆栈仅 dev 显示；同步 `console.error` 留底 + 2s 节流防刷屏。
- 后端 panic 钩子：先走常规日志，日志不可用时落盘到 `%TEMP%/asr_studio_crash.log` 兜底（二选一而非双写）；超 512KB 轮转为 `.1` 仅保留一份；时间戳用本地时间 RFC3339（`chrono::Local`）。
- 两者互不替代，禁止另加并行机制。

### 语言数据流（`cores/locale.rs` + `cores/config.rs` + `libs/hooks/config.svelte.ts` + `libs/i18n/locale.svelte.ts`）

- 唯一持久化点是后端 `config.json` 的 `locale` 键，类型为 `Locale` 枚举（经 specta 导出为 `"en" | "zh-CN"` 联合类型，禁止裸 `string` 或类型断言；`Locale::parse` 仅支持这两项，繁体一律归 `zh-CN`，加语言时同步改解析、`locales/*.yml` 与前端文案）。
- 启动：后端先读持久化值，缺失则 `tauri_plugin_os::locale()` 探测并落库，再 `rust_i18n::set_locale`。
- 前端：`+layout.svelte` 挂载期后台经 `commands.getConfig` 水合配置（失败重试一次，不阻断首帧），再用 `config.locale` 调 `libs/i18n/locale.svelte.ts` 的 `alignLocale` 对齐（写 localStorage 缓存 + 更新响应式桥，不整页重载，否则语言闪烁）。刻意不做在 `+layout.ts` 的 `load()` 里——Tauri `invoke` 走 `window.fetch("ipc://...")`，接不进 SvelteKit 传给 `load` 的 `fetch`，且纯 SPA 下 `load` 相对首帧并无时序优势。
- 前端响应式（`libs/i18n/locale.svelte.ts`）：Paraglide 的 `getLocale` 本是普通函数，Svelte 感知不到语言变化，启动对齐（`reload: false`）后已渲染文案不会重渲染（首次启动残留 en 文案，刷新才恢复）。该模块用 `overwriteGetLocale` 把 `getLocale` 覆盖为读取 `$state`，渲染期所有 `m.*()` 自动建立响应式依赖，对齐时原地重渲染；不重载的语言变更只允许经 `alignLocale`（裸调 `setLocale(reload: false)` 会绕过同步）。
- 用户切换：`commands.updateConfig({ locale })` 先落盘再改内存（返回是否成功，调用方按返回值分支，禁止用状态相等代理推断）；运行时 `rust_i18n` 由 `config::apply_runtime_effects` 统一同步；前端随后用 Paraglide 默认 `setLocale` 重载。
- 更新命令 `restart`：桌面端永不结算（勿 `await`）、移动端返回错误走 `.failed()`；检查 120s 超时兜底，待重启态不被新检查覆盖。

### 初始化与首帧镜像（`libs/hooks/appearance.svelte.ts` + `src/app.html`）

- `initAppearance` 类「读存储 → 写内存 → 应用到 DOM」的初始化只允许跑一次，禁止进入跟踪型 `$effect`（init 读写同一批状态，被跟踪即形成「改动→重初始化」回路：未落盘的预览会被存量覆盖，字重滑块冻住即此因；必须包 `untrack`）。
- `app.html` 的首帧内联脚本是 init 在 JS 就绪前的同步镜像，两处键名与分支逻辑必须同步改。
- `localStorage` 存量键名即契约（改名即视为放弃老用户存量）：已发布的存量键冻结豁免，仅新增键统一加 `app.` 前缀，禁止裸通用名。

### 窗口与构建（`cores/config.rs` 的 `setup`）

- 主窗口初始 `visible: false`（防恢复闪烁），由 `setup` 按记住的窗口配置恢复后统一 `show`；任何提前返回前必须显示，否则永久黑屏；仅恢复 `main` 窗口。
- Vite 固定端口 `1420`，忽略监听 `src-tauri/**`，`clearScreen: false` 以保留 Rust 日志。
- 构建产物（`target/`、`build/`、`.svelte-kit/`、`src-tauri/gen/`、`node_modules/`、`src/libs/i18n/paraglide/`）均已忽略；`bindings.ts` 是生成物但需要提交；`Cargo.lock` 需要提交；`src-tauri/app-icon.svg` 为图标源文件（推荐正方形透明底 SVG，标称尺寸任意；PNG 备选 ≥1024）。

---

## 前后端交互约定

- 调用一律经 `src/libs/commands` 链式 API，禁止组件内裸 `invoke`：

```ts
// ✅ 推荐：链式 API + 默认值回落
import commands from "#libs/commands";
const config = await commands.getConfig().value(fallback);
const result = await commands.getConfig().result();
await commands.updateConfig({ locale }).success(onOk).failed(onFail);

// ❌ 禁止：裸 invoke + 手改绑定
import { invoke } from "@tauri-apps/api/core";
const config = await invoke<Config>("get_config");
```

- `EnhancedCommand` 三种用法：取值 `.value()` / 分支 `.result()` / 事务 `.success()/.failed()`。关键取值用 `.result()` 按 `status` 分支——`.value()` 的回落会把失败与空数据压成同一个值。
- 回调在 `await / value()` 之前链式注册；回调内只做幂等赋值 / toast 且保证不抛错（回调抛错只上报不扩散，`await` 仍得原结果；关键分支若放回调内会形成「状态未落但结果为 ok」的不一致）；多步分支 / 跨状态机流转必须用 `result()` 后置分支。
- 错误体：后端 `CommandError::Internal(...)`（`anyhow::Error` 经已有 `From` 自动转换），前端 `.failed()` 收到 `{ kind, message }`；未注册 `.failed()` 的失败会自动经 plugin-log 上报，不会静默丢失。禁止 `cores/` 反向依赖 `features/`；`features/` 只能依赖 `cores/` 的共享能力。
- 时间：后端 `chrono`；业务时间全链路 UTC，展示层转本地时区；禁止无时区信息的本地时间与 UTC 解析混用。
- Prettier 硬性约束：`plugins` 数组中 `prettier-plugin-tailwindcss` **必须在最后**；`importOrderTypeScriptVersion` 必须与 `package.json` 的 `typescript` 版本同步。

---

## 长任务约定

> 模型下载、语音识别是分钟级任务，约束如下，细节在实现时补齐。

- 进度经 Tauri 事件推送前端，事件名加 `asr:` 前缀；节流复用更新检查的写法，频繁进度不刷屏。
- 取消走独立命令，取消后后端停任务并清临时文件，前端回到空闲态。
- 失败带可读原因，错误体沿用 `CommandError::Internal(...)`，不断言、不静默丢。
- 模型文件只放应用数据目录，不进仓库；下载前校验体积与哈希，激活前空跑加载一次。

---

## 成对维护的配置

| 配置 A                                                   | 配置 B                                  | 校验                                   |
| -------------------------------------------------------- | --------------------------------------- | -------------------------------------- |
| 两个 workflow 的 `dtolnay/rust-toolchain` 的 `toolchain` | `rust-toolchain.toml`                   | 人工评审                               |
| `.prettierrc` 的 `importOrderTypeScriptVersion`          | `package.json` 的 `typescript`          | `check:sync`                           |
| Tauri 插件前后端版本：`pnpm-lock.yaml` 的 npm 包         | `Cargo.lock` 的 cargo 包（major.minor） | `check:sync`（升级入口 `update:all`）  |
| `.prettierignore`                                        | `.gitignore` 中的构建产物               | 人工评审（Prettier 不读 `.gitignore`） |
| 路径别名：`package.json` 的 `imports`                    | `tsconfig.aliases.json` 的 `paths`      | `check:sync`                           |
| CI backend 的 `changes` 路径过滤器                       | 新增的后端配置文件                      | 人工评审                               |

---

<!-- 维护说明：本文件承接原 AGENTS.md 的技术总览与项目结构章节；技术选型或结构变更时优先更新本文件，再改代码 -->
