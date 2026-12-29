// 三路快捷键与托盘同步事件的订阅和处理编排。
import commands from "#libs/commands";
import { reportCommandFailure } from "#libs/commands/cores";
import type { OutputReport } from "#libs/commands/types";
import { configValue, hydrateConfig } from "#libs/hooks/config.svelte";
import {
  directiveState,
  findDirectiveByPinyin,
  normalizeDirectivePinyin,
  refreshDirectives,
  suggestDirectivePinyin,
} from "#libs/hooks/directives.svelte";
import { withForegroundIoLock } from "#libs/hooks/foreground-io";
import { groupLabel, lexiconState, refreshLexicon } from "#libs/hooks/lexicon.svelte";
import { ShortcutCoordinator } from "#libs/hooks/shortcut-coordinator";
import {
  refreshServiceData,
  refreshServiceStatus,
  startTestRecording,
  stopAndTranscribe,
} from "#libs/hooks/service-actions";
import { serviceState } from "#libs/hooks/service-state.svelte";
import { m } from "#libs/i18n/paraglide/messages";
import { toast } from "#libs/utils/toast";

/** 快捷词库触发事件名（与 Rust 侧同名字面量会合，改名需两端同步） */
const SHORTCUT_QUICK_LEXICON_TRIGGER_EVENT = "quick-lexicon-trigger";

/** 三路快捷键操作锁与入口守卫：并发协调抽在独立模块，本文件只做接线与业务编排 */
const shortcutCoordinator = new ShortcutCoordinator();

/** 采集入口守卫所需的当前运行时快照 */
function shortcutGuardSnapshot() {
  return {
    recognizing: serviceState.recognizing,
    switching: serviceState.switching,
    serviceRunning: serviceState.status?.state === "running",
  };
}

let quickLexiconListening = false;

/** 订阅快捷词库触发（全局单例，根布局挂载一次）；非 Tauri 环境无事件可订，失败仅上报不抛错。 */
export async function listenQuickLexicon(): Promise<void> {
  if (quickLexiconListening) return;
  try {
    const { listen } = await import("@tauri-apps/api/event");
    await listen(SHORTCUT_QUICK_LEXICON_TRIGGER_EVENT, () => {
      void handleQuickLexiconTrigger();
    });
    quickLexiconListening = true;
  } catch (error) {
    reportCommandFailure("[service] quick lexicon listener unavailable", error);
  }
}

/**
 * 快捷词库触发处理：抓取当前选中文本并写入配置的目标分组，全程不显示本窗口。 服务未运行时直接忽略（注册与运行态同生命周期，防停启竞态）； 无选中 / 多行
 * / 全部跳过静默返回，有写入才刷新词库并提示。
 */
export async function handleQuickLexiconTrigger(): Promise<void> {
  await shortcutCoordinator.run("quickLexicon", shortcutGuardSnapshot(), async () => {
    const result = await withForegroundIoLock(() => commands.quickAddSelectionToLexicon().result());
    if (result.status === "error") {
      reportCommandFailure("[service] quick lexicon failed", result.error);
      return;
    }
    if (result.data.added === 0) return;
    await refreshLexicon();
    const stored = configValue("quick_lexicon_group", "global");
    const group =
      lexiconState.value.groups.find((item) => item.id === stored) ??
      lexiconState.value.groups.find((item) => item.is_global);
    const name = group == null ? stored : groupLabel(group);
    toast.success(m.lexicon_quick_added({ count: result.data.added, name }));
  });
}

/** 指令触发事件名（与 Rust 侧同名字面量会合，改名需两端同步） */
const SHORTCUT_DIRECTIVE_TRIGGER_EVENT = "directive-trigger";

let directiveListening = false;

/** 订阅指令触发（全局单例，根布局挂载一次）；非 Tauri 环境无事件可订，失败仅上报不抛错。 */
export async function listenDirective(): Promise<void> {
  if (directiveListening) return;
  try {
    const { listen } = await import("@tauri-apps/api/event");
    await listen(SHORTCUT_DIRECTIVE_TRIGGER_EVENT, () => {
      void handleDirectiveTrigger();
    });
    directiveListening = true;
  } catch (error) {
    reportCommandFailure("[service] directive listener unavailable", error);
  }
}

/**
 * 指令触发处理：空闲按直接开始录制（与语音键共用同一台录制机，停止者语义）； 录制中按则停止并转写原始文本，按拼音或原文精确匹配指令，命中回放，未命中静默。
 * 全程不显示本窗口，焦点留在用户当前应用；回放失败才提示。
 */
export async function handleDirectiveTrigger(): Promise<void> {
  await shortcutCoordinator.run("directive", shortcutGuardSnapshot(), async () => {
    let executionPending = false;
    try {
      if (serviceState.recording) {
        const result = await stopAndTranscribe(true);
        if (result == null) return;
        // 转写完成后立即进入执行态，覆盖匹配、回放与完成通知，避免浮窗中途隐藏再显示
        executionPending = true;
        await commands.beginDirectiveExecution().failed((failure) => {
          reportCommandFailure("[service] directive execution begin failed", failure);
        });
        await refreshDirectives();
        const spoken = normalizeDirectivePinyin(await suggestDirectivePinyin(result.text));
        const matched = findDirectiveByPinyin(directiveState.value, spoken, result.text, {
          enabled: configValue("pinyin_correction_enabled", false),
          rules: configValue("pinyin_correction_rules", []),
          applyRecognition: configValue("pinyin_correction_apply_recognition", true),
          applyDirective: configValue("pinyin_correction_apply_directive", true),
        });
        // 指令展示字段回填：命中与否、口语拼音、命中指令名均落盘到历史记录
        const stored = serviceState.history.find((item) => item.id === result.id);
        if (stored) {
          stored.spokenPinyin = spoken;
          stored.directiveHit = matched != null;
          stored.directiveName = matched?.name ?? "";
        }
        if (matched == null) {
          // 未命中同样走连续浮窗：开启指令提醒时由执行态直接转为未命中通知
          await commands.notifyDirectiveMissed(result.text).failed((failure) => {
            reportCommandFailure("[service] directive missed notice failed", failure);
          });
          return;
        }
        const replayed = await withForegroundIoLock(() =>
          commands.replayDirective(matched.id).result(),
        );
        if (replayed.status === "error") {
          toast.error(m.directives_replay_failed());
          reportCommandFailure("[service] directive replay failed", replayed.error);
        } else {
          // 文本指令与服务共用输出链路：降级到剪贴板时给出同口径提示
          if (replayed.data.output != null) warnOutputFallback(replayed.data.output);
          await commands.notifyDirectiveExecuted(matched.name).failed((failure) => {
            reportCommandFailure("[service] directive notice failed", failure);
          });
        }
        return;
      }
      // 热路径：已有选中与状态只同步快照（模型清单走全盘 stat，枚举设备碰硬件）；
      // 冷启动（未水合）才全量刷新，补齐默认模型与设备
      if (
        serviceState.selectedDevice != null &&
        serviceState.selectedModel != null &&
        serviceState.status != null
      ) {
        await refreshServiceStatus();
      } else {
        await refreshServiceData();
      }
      if (serviceState.status?.state !== "running") return;
      await startTestRecording();
    } finally {
      if (executionPending) {
        // 已进入完成通知时为空操作；未命中、回放失败或通知关闭时在此清空执行态
        await commands.finishDirectiveExecution().failed((failure) => {
          reportCommandFailure("[service] directive execution finish failed", failure);
        });
      }
    }
  });
}

/** 托盘状态同步事件名（与 Rust 侧 `features::tray::TRAY_STATE_CHANGED_EVENT` 同字面量） */
const TRAY_STATE_CHANGED_EVENT = "asr:tray-state-changed";

/** 托盘状态同步串行标记：短时间多次托盘动作合并为最新一次同步 */
let traySyncRunning = false;
let traySyncPending = false;

let trayStateListening = false;

/** 托盘动作后的前端同步：重新水合配置，再刷新选中项与服务状态 */
export async function handleTrayStateChanged(): Promise<void> {
  if (traySyncRunning) {
    traySyncPending = true;
    return;
  }
  traySyncRunning = true;
  try {
    do {
      traySyncPending = false;
      await hydrateConfig();
      await refreshServiceData();
    } while (traySyncPending);
  } finally {
    traySyncRunning = false;
  }
}

/** 订阅托盘状态同步（全局单例，根布局挂载一次）；非 Tauri 环境无事件可订，失败仅上报不抛错。 */
export async function listenTrayStateChanged(): Promise<void> {
  if (trayStateListening) return;
  try {
    const { listen } = await import("@tauri-apps/api/event");
    await listen(TRAY_STATE_CHANGED_EVENT, () => {
      void handleTrayStateChanged().catch((error: unknown) =>
        reportCommandFailure("[service] tray state sync failed", error),
      );
    });
    trayStateListening = true;
  } catch (error) {
    reportCommandFailure("[service] tray state listener unavailable", error);
  }
}

/** 快捷键语音触发事件名（与 Rust 侧同名字面量会合，改名需两端同步） */
const SHORTCUT_VOICE_TRIGGER_EVENT = "shortcut-voice-trigger";

let shortcutVoiceListening = false;

/** 订阅快捷键语音触发（全局单例，根布局挂载一次）； 非 Tauri 环境无事件可订，失败仅上报不抛错。 */
export async function listenShortcutVoice(): Promise<void> {
  if (shortcutVoiceListening) return;
  try {
    const { listen } = await import("@tauri-apps/api/event");
    await listen(SHORTCUT_VOICE_TRIGGER_EVENT, () => {
      void handleShortcutTrigger();
    });
    shortcutVoiceListening = true;
  } catch (error) {
    reportCommandFailure("[service] shortcut voice listener unavailable", error);
  }
}

/**
 * 快捷键触发处理：录制中则停止、转写并按配置输出；空闲且服务运行时直接开始录制。 全程不显示本窗口、不切换页面，焦点留在用户当前应用；结果进回显供事后查看。
 * 切换中或识别中直接忽略（防重入）。
 */
export async function handleShortcutTrigger(): Promise<void> {
  await shortcutCoordinator.run("voice", shortcutGuardSnapshot(), async () => {
    if (serviceState.recording) {
      const result = await stopAndTranscribe();
      if (!result) return;
      serviceState.result = result;
      const delivered = await outputResult(result.text);
      if (delivered) {
        // 经代理写入才触发响应式更新：`result` 是入库前的原始引用，直接改它不会通知订阅者
        const stored = serviceState.history.find((item) => item.id === result.id);
        if (stored) stored.output = delivered.via;
      }
      return;
    }
    // 热路径：已有选中与状态只同步快照（模型清单走全盘 stat，枚举设备碰硬件）；
    // 冷启动（未水合）才全量刷新，补齐默认模型与设备
    if (
      serviceState.selectedDevice != null &&
      serviceState.selectedModel != null &&
      serviceState.status != null
    ) {
      await refreshServiceStatus();
    } else {
      await refreshServiceData();
    }
    if (serviceState.status?.state !== "running") return;
    await startTestRecording();
  });
}

/** 按配置输出识别文本；降级或失败时提示用户（文本仍保留在回显区）。 成功返回后端报告（含实际通道，供历史记录回填），失败返回 `null`。 */
async function outputResult(text: string): Promise<OutputReport | null> {
  const delivered = await withForegroundIoLock(() => commands.outputText(text).result());
  if (delivered.status === "error") {
    toast.error(m.service_output_failed());
    reportCommandFailure("[service] output failed", delivered.error);
    return null;
  }
  if (delivered.data.fallback) warnOutputFallback(delivered.data);
  return delivered.data;
}

/** 输出降级提示：普通语音投递与文本指令共用同一口径 */
function warnOutputFallback(report: OutputReport): void {
  if (report.reason === "no_editable_focus") {
    toast.warning(m.service_output_no_focus());
  } else {
    toast.warning(m.service_output_fallback());
  }
}
