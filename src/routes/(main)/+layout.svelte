<script lang="ts">
  // 主窗口壳层：承接全局样式之外的启动水合、外观对齐、窗口关闭拦截、深链/快捷键订阅与提示挂载点。
  // 常规页面统一经 LayoutContainer 呈现；悬浮指示窗在 /indicator 分组外，不经过本壳层。
  import { ModeWatcher } from "mode-watcher";
  import { untrack } from "svelte";
  import { getCurrentWindow } from "@tauri-apps/api/window";
  import type { Snippet } from "svelte";
  import LayoutContainer from "#components/layout/layout-container.svelte";
  import RecordingIndicatorFallback from "#components/layout/recording-indicator-fallback.svelte";
  import { initAppearance } from "#libs/hooks/appearance.svelte";
  import { configState, configValue, hydrateConfig } from "#libs/hooks/config.svelte";
  import { initDeepLinks } from "#libs/hooks/deep-link.svelte";
  import {
    listenDirective,
    listenQuickLexicon,
    listenShortcutVoice,
    listenTrayStateChanged,
  } from "#libs/hooks/service.svelte";
  import { maybeAutoCheckForUpdate } from "#libs/hooks/updater.svelte";
  import ConfirmDialog from "#components/common/confirm-dialog.svelte";
  import ErrorBoundary from "#components/common/error-boundary.svelte";
  import { Toaster } from "#components/shadcn-svelte/sonner";
  import commands from "#libs/commands";
  import { reportCommandFailure } from "#libs/commands/cores";
  import { alignLocale } from "#libs/i18n/locale.svelte";
  import { m } from "#libs/i18n/paraglide/messages";
  import { getLocale } from "#libs/i18n/paraglide/runtime";

  const { children }: { children: Snippet } = $props();

  // 关闭确认弹窗开关；确认即真退出，取消仅关弹窗（窗口早已被 preventDefault 留住）
  let confirmCloseOpen = $state(false);

  // 外观首帧前对齐：读本地偏好并写入根变量，缺失时样式表默认值兜底，不阻断首帧
  // untrack 切断订阅：init 内读写同一批外观状态，被跟踪即形成“改动→重初始化”回路，
  // 未落盘的拖拽预览会被存量覆盖导致控件冻住
  $effect.pre(() => {
    untrack(() => initAppearance());
  });

  // 启动水合：以后端 config.json 为权威，水合完成后把前端语言对齐到它
  // （经 libs/i18n/locale.svelte.ts 的响应式桥 alignLocale 对齐：不整页重载，已渲染文案原地重渲染；
  // 水合失败则回落 Paraglide 本地策略，不阻断首帧；
  // 刻意不在 +layout.ts 的 load() 里做：Tauri invoke 底层走 window.fetch，SvelteKit
  // 会在 load 期间告警让用传给 load 的 fetch，而 invoke 接不进 event.fetch；
  // 本项目是纯 SPA，挂载期后台执行与原来 load 里 fire-and-forget 时序等价）
  // 本 effect 同步体内不读 configState（只在异步水合后读），不会订阅成跟踪回路
  $effect(() => {
    void hydrateInBackground();
  });

  /** 后台水合：与首帧渲染并发，完成后对齐语言；失败回落，不抛错 */
  async function hydrateInBackground(): Promise<void> {
    try {
      await hydrateConfig();
    } catch (error) {
      // 链式 API 永不 reject，此处仅防命令构造期同步抛错导致水合中断
      reportCommandFailure("[config] hydrate threw", error);
      return;
    }

    const locale = configState.value?.locale;
    if (locale && locale !== getLocale()) {
      alignLocale(locale);
    }
  }

  // 启动静默检查更新：开着开关才执行，单会话一次，非 Tauri 环境跳过
  $effect(() => {
    maybeAutoCheckForUpdate(configValue("auto_check_update", false));
  });

  // 窗口关闭统一接管：先阻止默认关闭，再按后端关闭行为分流；
  // 配置未水合时回落弹窗确认，绝不静默退出；浏览器预览无运行时则跳过注册
  $effect(() => {
    let cancelled = false;
    let unlisten: (() => void) | null = null;
    (async () => {
      try {
        const stop = await getCurrentWindow().onCloseRequested(async (event) => {
          await event.preventDefault();
          const behavior = configValue("close_behavior", "prompt");
          if (behavior === "minimize_to_tray") {
            await getCurrentWindow()
              .hide()
              .catch((error: unknown) =>
                reportCommandFailure("[window] failed to hide on close", error),
              );
            return;
          }
          if (behavior === "exit") {
            await commands
              .quitApp()
              .failed((failure) => reportCommandFailure("[window] failed to quit", failure));
            return;
          }
          confirmCloseOpen = true;
        });
        if (cancelled) {
          stop();
        } else {
          unlisten = stop;
        }
      } catch {
        // 非 Tauri 环境（浏览器预览）无窗口事件，直接跳过
      }
    })();
    return () => {
      cancelled = true;
      unlisten?.();
    };
  });

  /** 确认弹窗中真退出；弹窗已由通用组件关闭，进程结束故无需处理返回值，失败仅上报 */
  async function handleConfirmQuit(): Promise<void> {
    await commands
      .quitApp()
      .failed((failure) => reportCommandFailure("[window] failed to quit", failure));
  }

  // 深链入口：冷启动 + 运行中 + 次实例转发三路订阅，单会话一次，非 Tauri 环境跳过
  $effect(() => {
    let cancelled = false;
    let stop: (() => void) | null = null;
    (async () => {
      try {
        const stopLinks = await initDeepLinks();
        if (cancelled) {
          stopLinks();
        } else {
          stop = stopLinks;
        }
      } catch {
        // 非 Tauri 环境（浏览器预览）无深链事件，直接跳过
      }
    })();
    return () => {
      cancelled = true;
      stop?.();
    };
  });

  // 快捷键语音触发：会话级单例订阅，按下快捷键时按录制态开始或结束识别。
  // 注册与服务运行态同生命周期（后端在启动成功后接管、停止时解绑），
  // 故事件只在服务运行时到来；前端运行态守卫保留，防停启竞态。非 Tauri 环境无事件，直接跳过
  $effect(() => {
    void listenShortcutVoice().catch((error: unknown) =>
      reportCommandFailure("[service] shortcut voice listener failed", error),
    );
  });

  // 快捷词库触发：会话级单例订阅，按下快捷键时抓取选中文本并写入目标分组。
  // 生命周期与语音路一致，处理函数内按运行态与防重入守卫，静默语义见处理函数。
  $effect(() => {
    void listenQuickLexicon().catch((error: unknown) =>
      reportCommandFailure("[service] quick lexicon listener failed", error),
    );
  });

  // 指令触发：会话级单例订阅，按下快捷键时按录制态开始或结束录制。
  // 注册与服务运行态同生命周期，故事件只在服务运行时到来；前端运行态守卫保留，防停启竞态。
  $effect(() => {
    void listenDirective().catch((error: unknown) =>
      reportCommandFailure("[service] directive listener failed", error),
    );
  });

  // 托盘动作同步：托盘改配置 / 启停服务后重新水合配置与服务状态，主窗口隐藏时也保持同步
  $effect(() => {
    void listenTrayStateChanged().catch((error: unknown) =>
      reportCommandFailure("[service] tray state listener failed", error),
    );
  });
</script>

<!-- 跟随系统主题，并把 .dark 类同步到根元素 -->
<ModeWatcher defaultMode="system" />

<!-- 应用本体：DOM 顺序即焦点顺序，内容在前，浮层挂载点在内容之后 -->
<ErrorBoundary>
  <LayoutContainer>
    {@render children()}
  </LayoutContainer>
</ErrorBoundary>

<!-- 主窗口兜底指示：仅悬浮窗不可用时出现，层级高于布局内容但不拦截指针 -->
<RecordingIndicatorFallback />

<!-- 全局唯一的 Toast 挂载点：主题由 sonner 内部跟随 mode-watcher。
     挂在内容之后，避免有 toast 时它的关闭按钮抢到页面第一个 Tab 停靠点 -->
<Toaster position="bottom-right" richColors closeButton />

<!-- 关闭行为为弹窗提示时的确认框：平时不挂载，由关闭拦截按需打开 -->
<ConfirmDialog
  bind:open={confirmCloseOpen}
  title={m.settings_close_confirm_title()}
  description={m.settings_close_confirm_description()}
  cancelLabel={m.settings_close_confirm_cancel()}
  confirmLabel={m.settings_close_confirm_ok()}
  onConfirm={() => void handleConfirmQuit()}
/>
