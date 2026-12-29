[English](docs/README_en.md) | 简体中文

# ASR Studio

基于 Tauri v2 + SvelteKit 3 + Svelte 5 的本地语音识别桌面应用。录音、模型、识别全部在本机运行，全程离线可用；联网仅用于获取模型与检查更新。

## 界面预览

### 工作台（`/`）：服务状态 + 最近识别

![工作台](docs/images/home.png)

服务运行态、识别模型 / 录音设备 / 输出方式一屏可配；下方按模型、词库、指令分卡汇总用量，最近识别列出文本、音频时长与耗时。

### 语音服务（`/service`）：录制与输出配置

![语音服务](docs/images/service.png)

左侧为识别条数 / 字符总数 / 平均识别时间统计与本会话识别记录；右侧集中管理识别模型、录音设备、输出与粘贴方式、内容恢复，以及语音识别 / 语音指令 / 快捷收录三路快捷键与收录词库。

### 模型管理（`/models`）：按系列选型与校验

![模型管理](docs/images/models.png)

左侧按 FunASR Nano / Qwen3-ASR / SenseVoice 系列列出 9 个模型（含本地大小与就绪态）；右侧展示选中模型的说明、本地大小、安装位置与目录结构，支持打开目录、重新校验、更改目录与取消绑定，切换页面不中断下载。

### 词库（`/lexicon`）：分组与词条

![词库](docs/images/lexicon.png)

左侧分组（全局词库始终启用、自定义分组可开关）；右侧词条带拼音注音，支持按添加顺序排序、启用过滤、批量添加与新建，排序规则为原文完全一致优先，其余按权重 → 分组顺序 → 音节长度 → 添加顺序伸裁。

### 指令（`/directives`）：触发文本回放按键或插入文本

![指令](docs/images/directives.png)

左侧指令列表（如“整段删除”已启用）；右侧展示触发文本、触发拼音与操作内容：按键序列展示触发间隔与按下 / 松开事件（下方 104 键键盘按间隔循环预演），插入文本展示保留换行的多行内容，并按服务输出方式投递。

## 功能

- **本地离线识别**：基于 sherpa-onnx，录音、模型加载、解码全在本机完成，不出网。
- **录音与转写**：输入设备选择、录音启停、音频文件转写、转写取消与超时结算。
- **模型管理**：模型按需下载 / 取消 / 校验 / 删除、自定义模型目录、本地占用统计。
- **词库**：分组与词条管理、批量启用 / 复制 / 移动 / 删除、分组导入导出、拼音建议、选中文本快捷添加。
- **指令**：触发文本命中后回放按键序列（按下 / 松开平衡校验）或插入多行文本（复用服务输出通道）；104 键录制键盘（按住 / 点按双模式），分步编辑、拖拽排序与效果预览；本平台不支持的按键不可录制，回放前直接拒绝。
- **结果输出**：输入法注入 / 剪贴板 / 模拟粘贴三通道按配置切换，失败自动降级；输出前做焦点预检，无可输入焦点时直写剪贴板。
  - 注意：模拟粘贴与快捷收录的原剪贴板恢复支持文本与图片；文件列表、HTML 等其它格式会被跳过恢复（仅记日志，不阻断输出）。
  - 注意：模拟输入法通道在 Windows 上经过真机验证；Linux KDE Plasma Wayland（KWin 6.8+、libei 1.6+）通过 KWin EIS `ei_text` 输出，其他 Linux Wayland 环境失败时自动降级到剪贴板。
  - 注意：Windows 下若服务快捷键仅使用 Alt+[字母] 组合，可能因系统自身限制无法以模拟输入法方式输出，建议改用 Ctrl / Shift 组合或切换输出通道。
- **全局快捷键**：语音、快捷词库、指令三路，可按服务运行态自动对账；快捷收录与指令执行成功后可通过浮窗显示提醒（可在浮窗设置中独立开关并共用提醒时长）。
- **桌面集成**：系统托盘、无边框自绘标题栏、开机自启、窗口状态恢复、单实例聚焦 + 深链（`asr-studio://`）。
- **自动更新**：对接 GitHub Releases 的 `latest.json`，支持检查、下载安装与重启。
- **双语与外观**：`en` / `zh-CN` 双语界面；明暗主题、配色主题、字体族 / 字重 / 字号可调。
- **崩溃兜底**：前端 `ErrorBoundary` + 后端 panic 钩子落盘，不静默丢失。

## 技术栈

- 前端：SvelteKit 3（SPA，`adapter-static`）+ Svelte 5（runes）+ Tailwind CSS v4 + shadcn-svelte + Paraglide（`en` / `zh-CN`）+ tauri-specta 生成的前后端契约绑定。
- 后端：Tauri v2 + Rust（edition 2024，工具链锁定 `1.101.0`）；语音 `sherpa-onnx`，录音 `cpal`，拼音 `pinyin`，按键回放 `enigo`。
- 工具：包管理器 `pnpm@12.31.0`（Node `>= 26`）；`pnpm-lock.yaml` 与 `Cargo.lock` 均提交。

## 快速开始

```bash
# 环境：Node >= 26，pnpm@12.31.0，Rust 1.101.0
# Linux 另需系统依赖（WebKitGTK 等），见 .github/workflows/release.yml 的 Dependencies 步骤

pnpm install --frozen-lockfile   # 按锁文件安装依赖

pnpm tauri:dev                   # 完整桌面联调（Vite 固定端口 1420 + Tauri 窗口）
pnpm dev                         # 仅前端（浏览器中 Tauri 命令不可用，会自动降级）

pnpm format                      # 每次修改后必跑：Prettier + ESLint + cargo fmt
pnpm validate                    # 全量门禁：test + lint + check（含 cargo test 重生成绑定）
```

改完 `messages/` 文案后必须跑 `pnpm i18n:compile`，否则构建与 CI 会失败。

## 页面一览

| 路由          | 内容                                                |
| ------------- | --------------------------------------------------- |
| `/`           | 工作台：无就绪模型时三步引导，否则状态卡 + 最近识别 |
| `/service`    | 语音服务：服务启停、录音与转写                      |
| `/models`     | 模型管理：下载、校验、删除、自定义目录              |
| `/lexicon`    | 词库：分组与词条管理、批量操作、导入导出            |
| `/directives` | 指令：触发文本与按键序列管理、回放                  |
| `/settings`   | 设置：通用、外观与推送偏好                          |
| `/about`      | 关于：应用 / 项目 / 平台信息、诊断、更新            |

## 目录结构

```text
src/                 前端 SvelteKit SPA：routes/（页面）· components/（common / layout / shadcn-svelte）
                     · libs/（commands 契约链 · i18n · hooks · navigation · utils）· tests/（按源路径镜像，按场景拆分 + fixture）
src-tauri/           后端：src/{commands（薄封装）· cores（共享能力）· features（业务）· plugins/}
                     · locales/ · capabilities/ · tauri.conf.json
docs/                ARCHITECTURE.md（结构与设计不变量）· WORKFLOW.md（命令与流程）· README_en.md（英文版）· images/（界面截图）
static/              原样拷贝资源；.github/workflows/（ci.yml / release.yml）
```

分层单向依赖：`Svelte 组件 → libs/commands → commands/ → features/ · cores/`，`cores` 不得反向依赖 `features`。完整目录树与边界见 `docs/ARCHITECTURE.md`。

## 配置与发版

- 三处版本号联动：`package.json` + `src-tauri/tauri.conf.json` + `src-tauri/Cargo.toml`，经 `pnpm release`（bumpp）升级，打 `vX.Y.Z` 标签后由 `release.yml` 自动打包（deb / AppImage / rpm / dmg / msi / nsis）并生成更新签名与变更日志。
- 外部 URL 新增必须同步 `capabilities/*.json` 与 `tauri.conf.json` 的 CSP；Updater 私钥只走环境变量，永不进仓库。
- 提交走 Conventional Commits（英文，小写 `type`），由开发者手动提交；命令契约与验证矩阵见 `docs/WORKFLOW.md`。

## 文档

- `AGENTS.md`：常驻开发规范（红线、架构不变量、工作流门禁）。
- `docs/ARCHITECTURE.md`：架构、目录职责与设计不变量。
- `docs/WORKFLOW.md`：常用命令、国际化 / 命令契约 / 发版流程与验证矩阵。
- `docs/README_en.md`：本文的英文版。

## 许可

GPL-3.0-only，作者 Alfred Clark。闭源分发前请先评估 GPL 传染性义务。
