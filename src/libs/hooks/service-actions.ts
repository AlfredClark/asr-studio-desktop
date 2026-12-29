// 服务状态刷新、启停、选择与录制转写业务动作。
import commands from "#libs/commands";
import { reportCommandFailure } from "#libs/commands/cores";
import type { RecognitionRecord } from "#libs/hooks/service-history";
import { HISTORY_LIMIT } from "#libs/hooks/service-history";
import { serviceState } from "#libs/hooks/service-state.svelte";
import {
  resolveAndPersistDeviceSelection,
  resolveAndPersistModelSelection,
} from "#libs/hooks/service-selection";
import { configValue, updateConfig } from "#libs/hooks/config.svelte";
import { m } from "#libs/i18n/paraglide/messages";
import { toast } from "#libs/utils/toast";

/** 会话内记录 id 计数器：模块级，重启即清零 */
let recordSeq = 0;

/** 同步后端状态快照到内存；失败仅上报（调用方决定是否提示） */
async function syncStatus(): Promise<void> {
  await commands
    .serviceStatus()
    .success((status) => {
      serviceState.status = {
        state: status.state,
        modelId: status.model_id,
        loadMs: status.load_ms,
        backend: status.backend,
      };
    })
    .failed((failure) => {
      reportCommandFailure("[service] failed to sync status", failure);
    });
}

/** 仅同步后端状态快照：快捷键触发等热路径用，不拉模型/设备清单 */
export async function refreshServiceStatus(): Promise<void> {
  await syncStatus();
}

/** 服务模型清单脏标记：模型页增删/校验/改目录后置真，下次刷新重拉；首刷靠空清单触发 */
let serviceModelsStale = false;

/** 标记服务模型清单过期：模型域写操作后调用，下次 `refreshServiceData` 重拉清单 */
export function invalidateServiceModels(): void {
  serviceModelsStale = true;
}

/** 刷新模型与设备清单，并同步配置选中项（空配置 / 存量迁移回写默认值） */
export async function refreshServiceData(): Promise<void> {
  // 模型清单会话内缓存：`listModels` 走全盘 stat，切页就刷又慢又耗电；
  // 有缓存且未过期直接跳过，过期由模型域写操作经 `invalidateServiceModels` 标记
  if (serviceState.models.length === 0 || serviceModelsStale) {
    const result = await commands.listModels().result();
    if (result.status === "error") {
      reportCommandFailure("[service] failed to load models", result.error);
    } else {
      serviceState.models = result.data.filter((entry) => entry.status === "ready");
      serviceModelsStale = false;
    }
  }
  // 设备清单会话内只取一次：枚举会打开硬件，每次进页都刷又慢又有电流声；
  // 有缓存直接跳过后端调用，热插拔经下方 `refreshDevices` 手动重取
  if (serviceState.devices.length === 0) {
    const result = await commands.listInputDevices().result();
    if (result.status === "error") {
      toast.error(m.service_load_devices_failed());
      reportCommandFailure("[service] failed to load devices", result.error);
    } else if (serviceState.devices.length === 0) {
      // 并发竞态下的二次保护：两路同时进首刷时只留第一份结果
      serviceState.devices = result.data;
    }
  }
  await resolveAndPersistModelSelection();
  await resolveAndPersistDeviceSelection();
  await syncStatus();
}

/** 手动重取录音设备（热插拔）：录制中禁止，失败提示；成功后同步配置选中 */
export async function refreshDevices(): Promise<void> {
  if (serviceState.recording) return;
  const result = await commands.listInputDevices().result();
  if (result.status === "error") {
    toast.error(m.service_load_devices_failed());
    reportCommandFailure("[service] failed to reload devices", result.error);
    return;
  }
  serviceState.devices = result.data;
  await resolveAndPersistDeviceSelection();
}

/** 启动服务：只接受已选中的就绪模型，成功后同步快照并核验语音键注册 */
export async function startService(): Promise<void> {
  const id = serviceState.selectedModel;
  if (id == null || serviceState.switching) return;
  serviceState.switching = true;
  try {
    await commands
      .startService(id)
      .success(() => {
        toast.success(m.service_started());
      })
      .failed((failure) => {
        toast.error(m.service_start_failed());
        reportCommandFailure("[service] start failed", failure);
      });
    await syncStatus();
  } finally {
    serviceState.switching = false;
  }
  await warnIfShortcutsInactive();
}

/** 停止服务：幂等成功，后端未运行也视为成功 */
export async function stopService(): Promise<void> {
  await commands
    .stopService()
    .success(() => {
      toast.success(m.service_stopped());
    })
    .failed((failure) => {
      toast.error(m.service_stop_failed());
      reportCommandFailure("[service] stop failed", failure);
    });
  await syncStatus();
}

/** 重启当前服务：语言等“加载时生效”的配置变更后调用；未运行或切换中直接跳过。返回是否仍处于运行态。 */
export async function restartService(): Promise<boolean> {
  const id = serviceState.selectedModel;
  if (id == null || serviceState.switching) return false;
  if (serviceState.status?.state !== "running") return true;
  serviceState.switching = true;
  let started = false;
  try {
    await commands.stopService().result();
    await commands
      .startService(id)
      .success(() => {
        started = true;
        toast.success(m.service_started());
      })
      .failed((failure) => {
        toast.error(m.service_start_failed());
        reportCommandFailure("[service] restart failed", failure);
      });
    await syncStatus();
  } finally {
    serviceState.switching = false;
  }
  if (started) await warnIfShortcutsInactive();
  return started;
}

/** 选择模型：选中项落盘后端配置；运行中切模型自动走“停旧启新”串行段，失败回滚选中项。 */
export async function selectModel(id: string): Promise<void> {
  // 切换中重复点选直接忽略：先判后写，避免选中态与实际运行长期不一致
  if (serviceState.switching) return;
  const previous = serviceState.selectedModel;
  if (!(await updateConfig({ service_selected_model: id }))) return;
  serviceState.selectedModel = id;
  if (serviceState.status?.state !== "running") return;
  if (serviceState.status.modelId === id) return;
  serviceState.switching = true;
  try {
    await commands.stopService().result();
    const started = await commands.startService(id).result();
    if (started.status === "error") {
      // 切模型失败回滚选中：状态以实际运行为准，不留“选了但没跑起来”的假象
      await updateConfig({ service_selected_model: previous ?? "" });
      serviceState.selectedModel = previous;
      toast.error(m.service_start_failed());
      reportCommandFailure("[service] switch failed", started.error);
    } else {
      toast.success(m.service_started());
    }
    await syncStatus();
  } finally {
    serviceState.switching = false;
  }
  await warnIfShortcutsInactive();
}

/** 启动成功后核验三路服务期快捷键：存量组合未注册（被占用或非法）即提示换组合。 停止态与未配置直接跳过——注册与服务运行态同生命周期，查了也是假阴性。 */
async function warnIfShortcutsInactive(): Promise<void> {
  if (serviceState.status?.state !== "running") return;
  const checks: { combo: string; message: () => string; tag: string }[] = [
    {
      combo: configValue("shortcut_voice", "").trim(),
      message: m.settings_voice_not_registered,
      tag: "[service] voice shortcut check failed",
    },
    {
      combo: configValue("shortcut_quick_lexicon", "").trim(),
      message: m.settings_quick_lexicon_not_registered,
      tag: "[service] quick lexicon shortcut check failed",
    },
    {
      combo: configValue("shortcut_directive", "").trim(),
      message: m.settings_directive_not_registered,
      tag: "[service] directive shortcut check failed",
    },
  ];
  for (const check of checks) {
    if (!check.combo) continue;
    const result = await commands.isShortcutRegistered(check.combo).result();
    if (result.status === "error") {
      reportCommandFailure(check.tag, result.error);
      continue;
    }
    if (!result.data) {
      toast.warning(check.message());
    }
  }
}

/** 选择设备：选中项落盘后端配置；录制中禁止切换（页面按钮已禁用，此处二次拦截） */
export async function selectDevice(id: string): Promise<void> {
  if (serviceState.recording) return;
  if (!(await updateConfig({ service_selected_device: id }))) return;
  serviceState.selectedDevice = id;
}

/** 开始测试录制：服务必须运行中，重复点击直接忽略 */
export async function startTestRecording(): Promise<void> {
  const deviceId = serviceState.selectedDevice;
  if (
    deviceId == null ||
    serviceState.status?.state !== "running" ||
    serviceState.recording ||
    serviceState.recognizing ||
    serviceState.switching
  ) {
    return;
  }
  await commands
    .startRecording(deviceId)
    .success(() => {
      serviceState.recording = true;
      serviceState.result = null;
    })
    .failed((failure) => {
      toast.error(m.service_record_failed());
      reportCommandFailure("[service] record failed", failure);
    });
}

/** 结束录制并识别：存档落盘后调转写，结果回显，用时一并展示；仅回显不输出 */
export async function stopTestRecording(): Promise<void> {
  const result = await stopAndTranscribe();
  if (result) serviceState.result = result;
}

/**
 * 停止录制并转写（共用内核）：测试按钮只取回显，快捷键流程拿到结果再按配置输出。 失败已在内部提示并上报，调用方按 `null`
 * 收尾即可；成功结果同时记入会话历史。
 *
 * `raw` 为真时跳过词库后处理（指令触发匹配用原始文本）。
 */
export async function stopAndTranscribe(raw = false): Promise<RecognitionRecord | null> {
  if (!serviceState.recording || serviceState.recognizing) return null;
  serviceState.recording = false;
  serviceState.recognizing = true;
  try {
    const record = await commands.stopRecording().result();
    if (record.status === "error") {
      toast.error(m.service_record_failed());
      reportCommandFailure("[service] stop record failed", record.error);
      return null;
    }
    const fileName = record.data.path.split(/[/\\]/).pop() ?? record.data.path;
    const transcribed = raw
      ? await commands.transcribeFileRaw(record.data.path).result()
      : await commands.transcribeFile(record.data.path).result();
    if (transcribed.status === "error") {
      if (isTranscribeCancelledFailure(transcribed.error.message)) {
        toast.message(m.service_recognize_cancelled());
      } else if (isTranscribeBusyFailure(transcribed.error.message)) {
        toast.warning(m.service_recognize_busy());
      } else {
        toast.error(m.service_recognize_failed());
      }
      reportCommandFailure("[service] transcribe failed", transcribed.error);
      return null;
    }
    const entry: RecognitionRecord = {
      text: transcribed.data.text,
      audioSec: transcribed.data.audio_sec ?? 0,
      inferMs: transcribed.data.infer_ms,
      segments: transcribed.data.segments,
      fileName,
      id: (recordSeq += 1),
      at: Date.now(),
      kind: raw ? "directive" : "voice",
      // 投递通道由调用方回填：快捷键输出成功后写实际通道，其余流程保持空
      output: null,
      // 指令展示字段由指令流程回填：口语拼音、是否命中、命中指令名
      spokenPinyin: "",
      directiveHit: false,
      directiveName: "",
    };
    // 会话历史：测试按钮与快捷键两路共用同一内核，此处一次记入，最新在前、超限截尾
    serviceState.history.unshift(entry);
    if (serviceState.history.length > HISTORY_LIMIT) {
      serviceState.history.length = HISTORY_LIMIT;
    }
    return entry;
  } finally {
    serviceState.recognizing = false;
  }
}

/** 后端转写忙错误字面量（与 Rust 侧 `TRANSCRIBE_BUSY_MESSAGE` 会合，改名需两端同步） */
export const TRANSCRIBE_BUSY_MESSAGE = "transcription already in progress";
/** 后端转写取消口径（与 Rust 侧 `TRANSCRIBE_CANCELLED_MESSAGE` 会合，改名需两端同步） */
export const TRANSCRIBE_CANCELLED_MESSAGE = "transcription cancelled";

/** 是否为“已有转写占用”失败：命中则提示稍候而非报失败；纯函数，可单测 */
export function isTranscribeBusyFailure(message: unknown): boolean {
  return typeof message === "string" && message.includes(TRANSCRIBE_BUSY_MESSAGE);
}

/** 是否为“转写已取消”：命中则静默收尾（仅提示已取消），不报失败；纯函数，可单测 */
export function isTranscribeCancelledFailure(message: unknown): boolean {
  return typeof message === "string" && message.includes(TRANSCRIBE_CANCELLED_MESSAGE);
}

/** 取消当前转写：后端 200ms 内以取消结算，等待中的识别提前返回；幂等 */
export async function cancelTranscription(): Promise<void> {
  await commands.cancelTranscription().failed((failure) => {
    reportCommandFailure("[service] cancel transcribe failed", failure);
  });
}
