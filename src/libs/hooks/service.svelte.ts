// 识别服务的全局状态：模型切换自动停启、录制与识别互斥，切页不丢失。
// 服务启停与模型切换走命令结算分支；状态以 `serviceStatus` 查询为准，
// 前端不做本地推断（后端是唯一真值，与配置中心的约定一致）。
import commands from "#libs/commands";
import { reportCommandFailure } from "#libs/commands/cores";
import type {
  AudioDevice,
  ModelEntry,
  OutputReport,
  OutputVia,
  ServiceBackendKind,
  TextSegment,
} from "#libs/commands/types";
import { configValue, hydrateConfig, updateConfig } from "#libs/hooks/config.svelte";
import {
  directiveState,
  findDirectiveByPinyin,
  normalizeDirectivePinyin,
  refreshDirectives,
  suggestDirectivePinyin,
} from "#libs/hooks/directives.svelte";
import { groupLabel, lexiconState, refreshLexicon } from "#libs/hooks/lexicon.svelte";
import { m } from "#libs/i18n/paraglide/messages";
import { toast } from "#libs/utils/toast";

/** 服务运行快照（后端 `ServiceStatus` 的前端镜像，`null` 表示尚未查询） */
export interface ServiceSnapshot {
  /** Stopped | starting | running */
  state: "stopped" | "starting" | "running";
  /** 已加载（或正在加载）的模型 id */
  modelId: string | null;
  /** 加载耗时毫秒 */
  loadMs: number | null;
  /** 当前后端；停止态回落内部服务，仅展示用 */
  backend: ServiceBackendKind;
}

/** 单次识别测试的结果回显 */
export interface TestResult {
  /** 识别文本 */
  text: string;
  /** 音频时长秒 */
  audioSec: number;
  /** 推理耗时毫秒 */
  inferMs: number;
  /** 存档文件名 */
  fileName: string;
}

/** 会话级识别记录：`TestResult` 加 id、完成时间戳与来源；只放会话内存，重启即失效 */
export interface RecognitionRecord extends TestResult {
  /** 会话内自增 id */
  id: number;
  /** 完成时间戳（UTC 毫秒，展示层转本地时区） */
  at: number;
  /** 记录来源：语音识别为文本，指令触发为指令（raw 转写走指令通道） */
  kind: "voice" | "directive";
  /** 实际投递通道：快捷键输出成功后回填；测试按钮与指令回放不走文本输出，恒为 `null` */
  output: OutputVia | null;
  /** 词库替换展示片段：语音记录的后处理可视化；指令记录恒为空 */
  segments: TextSegment[];
  /** 指令触发时的口语拼音（归一化后）；语音记录恒为 `""` */
  spokenPinyin: string;
  /** 指令是否命中：语音记录恒为 `false`，仅 `kind === "directive"` 时有意义 */
  directiveHit: boolean;
  /** 命中的指令名；未命中或语音记录恒为 `""` */
  directiveName: string;
}

/** 历史上限：最新在前，超限截尾，避免长会话内存膨胀 */
export const HISTORY_LIMIT = 100;

/** 识别记录筛选取值：按来源过滤，`all` 不过滤 */
export type ServiceHistoryFilter = "all" | "voice" | "directive";

/** 默认筛选：全部展示 */
export const DEFAULT_SERVICE_HISTORY_FILTER: ServiceHistoryFilter = "all";

/** 筛选持久化键名，改名即视为放弃老用户存量 */
export const SERVICE_HISTORY_FILTER_STORAGE_KEY = "app.service-history-filter";

/** 校验筛选取值，脏数据回落时使用 */
export function isServiceHistoryFilter(value: unknown): value is ServiceHistoryFilter {
  return (
    typeof value === "string" &&
    (["all", "voice", "directive"] as readonly string[]).includes(value)
  );
}

/** 读取持久化筛选，缺失或非法一律回落全部展示 */
export function loadServiceHistoryFilter(): ServiceHistoryFilter {
  try {
    if (typeof localStorage === "undefined") {
      return DEFAULT_SERVICE_HISTORY_FILTER;
    }
    const stored = localStorage.getItem(SERVICE_HISTORY_FILTER_STORAGE_KEY);
    return isServiceHistoryFilter(stored) ? stored : DEFAULT_SERVICE_HISTORY_FILTER;
  } catch {
    // 隐私模式等存储不可用时按默认值渲染，不阻塞首帧
    return DEFAULT_SERVICE_HISTORY_FILTER;
  }
}

/** 持久化筛选：落盘失败仅影响下次启动的默认值，本次会话不受影响 */
export function saveServiceHistoryFilter(next: ServiceHistoryFilter): void {
  try {
    if (typeof localStorage === "undefined") return;
    localStorage.setItem(SERVICE_HISTORY_FILTER_STORAGE_KEY, next);
  } catch {
    // 落盘失败静默忽略
  }
}

/** 按来源过滤识别记录：`all` 不过滤，其余只留对应来源 */
export function filterHistoryByKind(
  records: RecognitionRecord[],
  mode: ServiceHistoryFilter,
): RecognitionRecord[] {
  if (mode === "all") return records;
  return records.filter((record) => record.kind === mode);
}

/** 会话内记录 id 计数器：模块级，重启即清零 */
let recordSeq = 0;

/** 历史统计：条数 / 字符总数（`text.length` 求和）/ 推理耗时均值毫秒（空历史为 `null`） */
export function summarizeHistory(records: RecognitionRecord[]): {
  count: number;
  totalChars: number;
  avgInferMs: number | null;
} {
  const count = records.length;
  if (count === 0) return { count: 0, totalChars: 0, avgInferMs: null };
  let totalChars = 0;
  let totalInferMs = 0;
  for (const record of records) {
    totalChars += record.text.length;
    totalInferMs += record.inferMs;
  }
  return { count, totalChars, avgInferMs: totalInferMs / count };
}

/** 跨页面共享的服务状态；选择项只放会话内存，不落盘 */
export const serviceState = $state<{
  /** 后端状态快照 */
  status: ServiceSnapshot | null;
  /** 可选模型（仅就绪） */
  models: ModelEntry[];
  /** 录音设备 */
  devices: AudioDevice[];
  /** 当前选中的模型 id */
  selectedModel: string | null;
  /** 当前选中的设备 id */
  selectedDevice: string | null;
  /** 录制中 */
  recording: boolean;
  /** 识别中（转写命令结算前） */
  recognizing: boolean;
  /** 模型切换中（停旧启新串行段） */
  switching: boolean;
  /** 最近一次识别结果 */
  result: TestResult | null;
  /** 会话级识别历史：最新在前，只放会话内存，重启即失效 */
  history: RecognitionRecord[];
}>({
  status: null,
  models: [],
  devices: [],
  selectedModel: null,
  selectedDevice: null,
  recording: false,
  recognizing: false,
  switching: false,
  result: null,
  history: [],
});

/** “系统默认”输入选项 id：与后端 `features::audio::DEFAULT_DEVICE_ID` 同字面量， 改名需两端同步 */
export const DEFAULT_DEVICE_ID = "default";

/** 设备下拉展示名：合成项走本地化文案，否则用系统上报的原名 */
export function deviceLabel(device: AudioDevice): string {
  return device.id === DEFAULT_DEVICE_ID ? m.service_device_system_default() : device.name;
}

/** 选中模型持久化键：迁移期兼容存量，迁入后端配置后清理；改名即视为放弃老用户存量 */
export const SELECTED_MODEL_STORAGE_KEY = "app.service-selected-model";
/** 选中设备持久化键：迁移期兼容存量，迁入后端配置后清理；改名即视为放弃老用户存量 */
export const SELECTED_DEVICE_STORAGE_KEY = "app.service-selected-device";
/** 选中项的配置键：后端 `config.json` 是唯一状态源 */
type SelectionConfigKey = "service_selected_model" | "service_selected_device";

/** 读存量选中：缺失、空串、存储不可用一律回落 `null`，调用方走默认选中逻辑 */
export function loadStoredSelection(key: string): string | null {
  try {
    if (typeof localStorage === "undefined") return null;
    const stored = localStorage.getItem(key)?.trim();
    return stored ? stored : null;
  } catch {
    // 隐私模式等存储不可用时按无存量处理，不阻塞水合
    return null;
  }
}

/** 清理已迁移 / 已失效的存量键：落盘失败静默忽略，下次启动再清理 */
function removeStoredSelection(key: string): void {
  try {
    if (typeof localStorage === "undefined") return;
    localStorage.removeItem(key);
  } catch {
    // 存储不可用时忽略
  }
}

/** 取出可迁移的 localStorage 存量：配置已有值或存量失效时直接清理并返回 `null` */
function takeLegacySelection(
  storageKey: string,
  configKey: SelectionConfigKey,
  isValid: (id: string) => boolean,
): string | null {
  const legacy = loadStoredSelection(storageKey);
  if (legacy == null) return null;
  if (configValue(configKey, "").trim() === "" && isValid(legacy)) {
    return legacy;
  }
  removeStoredSelection(storageKey);
  return null;
}

/** 按配置与已加载清单解析选中模型：配置值有效优先，否则回落首个就绪模型 */
function resolveModelSelection(): string | null {
  const stored = configValue("service_selected_model", "").trim();
  if (stored !== "" && serviceState.models.some((entry) => entry.id === stored)) {
    return stored;
  }
  return serviceState.models[0]?.id ?? null;
}

/** 按配置与已加载清单解析选中设备：配置值有效优先，否则系统默认→物理默认→首个设备 */
function resolveDeviceSelection(): string | null {
  const stored = configValue("service_selected_device", "").trim();
  if (stored !== "" && serviceState.devices.some((device) => device.id === stored)) {
    return stored;
  }
  return (
    serviceState.devices.find((device) => device.id === DEFAULT_DEVICE_ID)?.id ??
    serviceState.devices.find((device) => device.is_default)?.id ??
    serviceState.devices[0]?.id ??
    null
  );
}

/** 把解析后的模型选中写回配置（旧存量优先迁移），失败保留存量键待下次重试 */
async function resolveAndPersistModelSelection(): Promise<void> {
  if (serviceState.models.length === 0) {
    serviceState.selectedModel = null;
    return;
  }
  const legacy = takeLegacySelection(SELECTED_MODEL_STORAGE_KEY, "service_selected_model", (id) =>
    serviceState.models.some((entry) => entry.id === id),
  );
  const resolved = legacy ?? resolveModelSelection();
  serviceState.selectedModel = resolved;
  if (resolved == null) return;
  if (configValue("service_selected_model", "").trim() === resolved) {
    if (legacy != null) removeStoredSelection(SELECTED_MODEL_STORAGE_KEY);
    return;
  }
  if (await updateConfig({ service_selected_model: resolved })) {
    removeStoredSelection(SELECTED_MODEL_STORAGE_KEY);
  }
}

/** 把解析后的设备选中写回配置（旧存量优先迁移），失败保留存量键待下次重试 */
async function resolveAndPersistDeviceSelection(): Promise<void> {
  if (serviceState.devices.length === 0) {
    serviceState.selectedDevice = null;
    return;
  }
  const legacy = takeLegacySelection(SELECTED_DEVICE_STORAGE_KEY, "service_selected_device", (id) =>
    serviceState.devices.some((device) => device.id === id),
  );
  const resolved = legacy ?? resolveDeviceSelection();
  serviceState.selectedDevice = resolved;
  if (resolved == null) return;
  if (configValue("service_selected_device", "").trim() === resolved) {
    if (legacy != null) removeStoredSelection(SELECTED_DEVICE_STORAGE_KEY);
    return;
  }
  if (await updateConfig({ service_selected_device: resolved })) {
    removeStoredSelection(SELECTED_DEVICE_STORAGE_KEY);
  }
}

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
async function stopAndTranscribe(raw = false): Promise<RecognitionRecord | null> {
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

/** 快捷词库触发事件名（与 Rust 侧同名字面量会合，改名需两端同步） */
const SHORTCUT_QUICK_LEXICON_TRIGGER_EVENT = "quick-lexicon-trigger";

/** 快捷词库触发处理中：防重复提交（抓取阻塞约 500ms） */
let quickLexiconBusy = false;

/** 前台输入串行队列：快捷收录抓取、语音文本输出与指令回放共用，避免剪贴板/模拟按键互相污染 */
let foregroundIoQueue: Promise<void> = Promise.resolve();

/** 在串行队列中执行前台输入任务：任务失败也会释放队列 */
async function withForegroundIoLock<T>(task: () => Promise<T>): Promise<T> {
  const previous = foregroundIoQueue;
  let release = (): void => {};
  foregroundIoQueue = new Promise<void>((resolve) => {
    release = resolve;
  });
  await previous;
  try {
    return await task();
  } finally {
    release();
  }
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
  if (
    quickLexiconBusy ||
    voiceBusy ||
    directiveBusy ||
    serviceState.recognizing ||
    serviceState.switching ||
    serviceState.status?.state !== "running"
  ) {
    return;
  }
  quickLexiconBusy = true;
  try {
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
  } finally {
    quickLexiconBusy = false;
  }
}

/** 指令触发事件名（与 Rust 侧同名字面量会合，改名需两端同步） */
const SHORTCUT_DIRECTIVE_TRIGGER_EVENT = "directive-trigger";

/** 语音快捷键处理中：覆盖启动、停止转写与输出；录音持续期间会释放，允许另一路停止键收尾 */
let voiceBusy = false;

/** 指令触发处理中：防重复提交（转写 + 回放为长任务） */
let directiveBusy = false;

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
  if (voiceBusy || directiveBusy || serviceState.switching || serviceState.recognizing) return;
  directiveBusy = true;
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
    directiveBusy = false;
  }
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
  if (voiceBusy || directiveBusy || serviceState.switching || serviceState.recognizing) return;
  voiceBusy = true;
  try {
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
  } finally {
    voiceBusy = false;
  }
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
