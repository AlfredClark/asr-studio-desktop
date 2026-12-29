// 服务 hook 单测共享替身与工厂：mock 对象集中于此，测试文件只负责 vi.mock 注册与用例。

import { vi } from "vitest";
import { EnhancedCommand } from "#libs/commands/cores";
import type { AudioDevice, ModelEntry } from "#libs/commands/types";
import type { RecognitionRecord } from "#libs/hooks/service.svelte";
import type { AppConfig } from "#libs/hooks/config.svelte";

export interface ServiceTestEnv {
  serviceState: typeof import("#libs/hooks/service.svelte").serviceState;
  configState: { value: AppConfig | null };
}

export const commandMocks = {
  listModels: vi.fn(),
  listInputDevices: vi.fn(),
  serviceStatus: vi.fn(),
  startService: vi.fn(),
  stopService: vi.fn(),
  startRecording: vi.fn(),
  stopRecording: vi.fn(),
  transcribeFile: vi.fn(),
  transcribeFileRaw: vi.fn(),
  cancelTranscription: vi.fn(),
  outputText: vi.fn(),
  isShortcutRegistered: vi.fn(),
  quickAddSelectionToLexicon: vi.fn(),
  replayDirective: vi.fn(),
  beginDirectiveExecution: vi.fn(),
  finishDirectiveExecution: vi.fn(),
  notifyDirectiveExecuted: vi.fn(),
  notifyDirectiveMissed: vi.fn(),
  updateConfig: vi.fn(),
  getConfig: vi.fn(),
};

export const directiveStateMock: { value: import("#libs/commands/types").Directive[] } = {
  value: [],
};
export const findDirectiveByPinyinMock = vi.fn();
export const refreshDirectivesMock = vi.fn();
export const suggestDirectivePinyinMock = vi.fn();

export const lexiconStateMock: {
  value: {
    version: number;
    groups: import("#libs/commands/types").LexiconGroup[];
    entries: never[];
    active_group_ids: string[];
  };
} = {
  value: { version: 1, groups: [], entries: [], active_group_ids: [] },
};
export const refreshLexiconMock = vi.fn();

export const toastMocks = {
  success: vi.fn(),
  error: vi.fn(),
  warning: vi.fn(),
};

export const gotoMock = vi.fn();

export const model: ModelEntry = {
  id: "sense-voice-int8",
  category: "sense_voice",
  display_name: "SenseVoice int8",
  tarball_bytes: 163_002_883,
  required_bytes: 239_549_735,
  local_bytes: 0,
  status: "ready",
  local_path: "/models",
  page_url: "https://github.com/k2-fsa/sherpa-onnx/releases/tag/asr-models",
  custom_dir: null,
  manual: false,
};

export const device: AudioDevice = { id: "0", name: "Microphone", is_default: true };

export type FakeResult =
  { status: "ok"; data: unknown } | { status: "error"; error: { kind: string; message: string } };

/** 与 `EnhancedCommand` 行为一致的替身：按分支跑回调后结算结果 */
export function fakeCommand(result: FakeResult): {
  success: (handler: (data: never) => unknown) => unknown;
  failed: (failure: (never: never) => unknown) => unknown;
  result: () => Promise<FakeResult>;
} {
  const chain = {
    success(handler: (data: never) => unknown) {
      if (result.status === "ok") handler(result.data as never);
      return chain;
    },
    failed(handler: (failure: never) => unknown) {
      if (result.status === "error") handler(result.error as never);
      return chain;
    },
    result() {
      return Promise.resolve(result);
    },
  };
  return chain;
}

/** 可手动结算的命令替身：复用真实链式封装，保证 then/result/success/failed 语义一致 */
export function pendingCommand(promise: Promise<FakeResult>): EnhancedCommand<FakeResult> {
  return new EnhancedCommand(promise);
}

/** 把服务状态刷成运行中且状态查询成功 */
export function runningStatus(): void {
  commandMocks.serviceStatus.mockReturnValue(
    fakeCommand({
      status: "ok",
      data: {
        state: "running",
        model_id: model.id,
        display_name: model.display_name,
        load_ms: 800,
      },
    }) as never,
  );
}

/** 按原套件 beforeEach 口径重置服务状态、命令替身与配置态 */
export function resetServiceTestEnv({ serviceState, configState }: ServiceTestEnv): void {
  vi.clearAllMocks();
  serviceState.status = null;
  serviceState.models = [];
  serviceState.devices = [];
  serviceState.selectedModel = null;
  serviceState.selectedDevice = null;
  serviceState.recording = false;
  serviceState.recognizing = false;
  serviceState.switching = false;
  serviceState.result = null;
  serviceState.history = [];
  commandMocks.listModels.mockReturnValue(fakeCommand({ status: "ok", data: [model] }) as never);
  commandMocks.listInputDevices.mockReturnValue(
    fakeCommand({ status: "ok", data: [device] }) as never,
  );
  commandMocks.serviceStatus.mockReturnValue(
    fakeCommand({
      status: "ok",
      data: { state: "stopped", model_id: null, display_name: null, load_ms: null },
    }) as never,
  );
  commandMocks.startService.mockReturnValue(fakeCommand({ status: "ok", data: null }) as never);
  commandMocks.stopService.mockReturnValue(fakeCommand({ status: "ok", data: null }) as never);
  commandMocks.startRecording.mockReturnValue(fakeCommand({ status: "ok", data: null }) as never);
  commandMocks.stopRecording.mockReturnValue(
    fakeCommand({
      status: "ok",
      data: { path: "/records/a.wav", file_name: "a.wav", seconds: 2.5 },
    }) as never,
  );
  commandMocks.transcribeFile.mockReturnValue(
    fakeCommand({
      status: "ok",
      data: { text: "你好", audio_sec: 2.5, infer_ms: 300, segments: [] },
    }) as never,
  );
  commandMocks.outputText.mockReturnValue(
    fakeCommand({
      status: "ok",
      data: { via: "clipboard", fallback: false, reason: "as_configured" },
    }) as never,
  );
  commandMocks.isShortcutRegistered.mockReturnValue(
    fakeCommand({ status: "ok", data: true }) as never,
  );
  commandMocks.quickAddSelectionToLexicon.mockReturnValue(
    fakeCommand({ status: "ok", data: { added: 0, skipped: 0 } }) as never,
  );
  commandMocks.transcribeFileRaw.mockReturnValue(
    fakeCommand({
      status: "ok",
      data: { text: "你好", audio_sec: 2.5, infer_ms: 300, segments: [] },
    }) as never,
  );
  commandMocks.replayDirective.mockReturnValue(
    fakeCommand({ status: "ok", data: { executed: 4, output: null } }) as never,
  );
  commandMocks.beginDirectiveExecution.mockReturnValue(
    fakeCommand({ status: "ok", data: null }) as never,
  );
  commandMocks.finishDirectiveExecution.mockReturnValue(
    fakeCommand({ status: "ok", data: null }) as never,
  );
  commandMocks.notifyDirectiveExecuted.mockReturnValue(
    fakeCommand({ status: "ok", data: null }) as never,
  );
  commandMocks.notifyDirectiveMissed.mockReturnValue(
    fakeCommand({ status: "ok", data: null }) as never,
  );
  commandMocks.updateConfig.mockImplementation((patch: Record<string, unknown>) => {
    const next = {
      ...(configState.value ?? {}),
      ...patch,
    } as unknown as AppConfig;
    return fakeCommand({ status: "ok", data: next }) as never;
  });
  commandMocks.getConfig.mockImplementation(() =>
    configState.value == null
      ? (fakeCommand({
          status: "error",
          error: { kind: "Internal", message: "config not hydrated" },
        }) as never)
      : (fakeCommand({ status: "ok", data: configState.value }) as never),
  );
  refreshDirectivesMock.mockResolvedValue(true);
  suggestDirectivePinyinMock.mockResolvedValue("da kai ji shi ben");
  findDirectiveByPinyinMock.mockReturnValue(null);
  refreshLexiconMock.mockResolvedValue(true);
  configState.value = null;
}

/** Node 环境桩 localStorage：每次调用都是全新空库 */
export function stubFilterStorage(): void {
  const store = new Map<string, string>();
  vi.stubGlobal("localStorage", {
    getItem: vi.fn((key: string) => store.get(key) ?? null),
    setItem: vi.fn((key: string, value: string) => {
      store.set(key, value);
    }),
    removeItem: vi.fn((key: string) => {
      store.delete(key);
    }),
  });
}

/** 构造识别记录测试数据 */
export function historyRecord(partial: {
  id: number;
  kind: "voice" | "directive";
}): RecognitionRecord {
  return {
    text: `记录${partial.id}`,
    audioSec: 1,
    inferMs: 100,
    segments: [],
    fileName: "a.wav",
    at: partial.id,
    output: null,
    spokenPinyin: "",
    directiveHit: false,
    directiveName: "",
    ...partial,
  };
}

/** Node 环境桩 localStorage：缺省空库，可选抛错模拟隐私模式 */
export function stubStorage(
  initial: Record<string, string> = {},
  failing = false,
): {
  setItem: ReturnType<typeof vi.fn>;
  removeItem: ReturnType<typeof vi.fn>;
} {
  const store = new Map(Object.entries(initial));
  const setItem = vi.fn((key: string, value: string) => {
    if (failing) throw new Error("denied");
    store.set(key, value);
  });
  const removeItem = vi.fn((key: string) => {
    store.delete(key);
  });
  vi.stubGlobal("localStorage", {
    getItem: vi.fn((key: string) => store.get(key) ?? null),
    setItem,
    removeItem,
  });
  return { setItem, removeItem };
}
