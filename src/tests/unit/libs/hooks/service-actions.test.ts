// 服务 hook 单测：识别服务动作。

import { beforeEach, describe, expect, it, vi } from "vitest";
import { m } from "#libs/i18n/paraglide/messages";
import commands from "#libs/commands";
import { toast } from "#libs/utils/toast";
import type { AppConfig } from "#libs/hooks/config.svelte";
import {
  TRANSCRIBE_BUSY_MESSAGE,
  TRANSCRIBE_CANCELLED_MESSAGE,
  isTranscribeBusyFailure,
  isTranscribeCancelledFailure,
  selectDevice,
  selectModel,
  serviceState,
  startService,
  startTestRecording,
  stopService,
  stopTestRecording,
} from "#libs/hooks/service.svelte";
import { configState } from "#libs/hooks/config.svelte";
import {
  device,
  fakeCommand,
  model,
  resetServiceTestEnv,
  runningStatus,
} from "./fixtures/service-test-fixtures";

vi.mock("#libs/commands", async () => {
  const { commandMocks } = await import("./fixtures/service-test-fixtures");
  return { default: commandMocks };
});

vi.mock("#libs/hooks/directives.svelte", async () => {
  const fixture = await import("./fixtures/service-test-fixtures");
  return {
    directiveState: fixture.directiveStateMock,
    findDirectiveByPinyin: fixture.findDirectiveByPinyinMock,
    normalizeDirectivePinyin: (pinyin: string) => pinyin,
    refreshDirectives: fixture.refreshDirectivesMock,
    suggestDirectivePinyin: fixture.suggestDirectivePinyinMock,
  };
});

vi.mock("#libs/hooks/lexicon.svelte", async () => {
  const fixture = await import("./fixtures/service-test-fixtures");
  return {
    groupLabel: (group: { is_global: boolean; name: string }) =>
      group.is_global ? "Global lexicon" : group.name,
    lexiconState: fixture.lexiconStateMock,
    refreshLexicon: fixture.refreshLexiconMock,
  };
});

vi.mock("#libs/utils/toast", async () => {
  const { toastMocks } = await import("./fixtures/service-test-fixtures");
  return { toast: toastMocks };
});

vi.mock("$app/navigation", async () => {
  const { gotoMock } = await import("./fixtures/service-test-fixtures");
  return { goto: gotoMock };
});

const mocked = vi.mocked(commands);
const mockedToast = vi.mocked(toast);

beforeEach(() => {
  resetServiceTestEnv({ serviceState, configState });
});

describe("识别服务动作", () => {
  it("启动服务成功后同步快照并提示", async () => {
    runningStatus();
    serviceState.selectedModel = model.id;

    await startService();

    expect(mocked.startService).toHaveBeenCalledWith(model.id);
    expect(serviceState.status?.state).toBe("running");
    expect(mockedToast.success).toHaveBeenCalled();
  });
  it("启动成功后语音键已注册不打扰", async () => {
    runningStatus();
    serviceState.selectedModel = model.id;
    configState.value = { shortcut_voice: "Ctrl+Alt+V" } as AppConfig;

    await startService();

    expect(mocked.isShortcutRegistered).toHaveBeenCalledWith("Ctrl+Alt+V");
    expect(mockedToast.warning).not.toHaveBeenCalled();
  });
  it("启动成功后语音键未注册提示换组合", async () => {
    runningStatus();
    serviceState.selectedModel = model.id;
    configState.value = { shortcut_voice: "Ctrl+Alt+V" } as AppConfig;
    mocked.isShortcutRegistered.mockReturnValue(
      fakeCommand({ status: "ok", data: false }) as never,
    );

    await startService();

    expect(mockedToast.warning).toHaveBeenCalled();
  });
  it("启动失败或未配置语音键时不核验注册", async () => {
    mocked.startService.mockReturnValue(
      fakeCommand({ status: "error", error: { kind: "Internal", message: "boom" } }) as never,
    );
    serviceState.selectedModel = model.id;

    await startService();

    expect(mocked.isShortcutRegistered).not.toHaveBeenCalled();
  });
  it("启动失败时报错且不抛错", async () => {
    mocked.startService.mockReturnValue(
      fakeCommand({ status: "error", error: { kind: "Internal", message: "boom" } }) as never,
    );
    serviceState.selectedModel = model.id;

    await startService();

    expect(mockedToast.error).toHaveBeenCalled();
  });
  it("停止服务后同步快照", async () => {
    await stopService();

    expect(mocked.stopService).toHaveBeenCalledOnce();
    expect(mockedToast.success).toHaveBeenCalled();
  });
  it("运行中切模型自动停旧启新", async () => {
    runningStatus();
    serviceState.status = { state: "running", modelId: model.id, loadMs: 800, backend: "internal" };
    const other = { ...model, id: "qwen3-0.6b-int8" };

    await selectModel(other.id);

    expect(mocked.stopService).toHaveBeenCalledOnce();
    expect(mocked.startService).toHaveBeenCalledWith(other.id);
    expect(serviceState.selectedModel).toBe(other.id);
    expect(serviceState.switching).toBe(false);
  });
  it("停止态切模型只记录选择不启停", async () => {
    await selectModel(model.id);

    expect(serviceState.selectedModel).toBe(model.id);
    expect(mocked.stopService).not.toHaveBeenCalled();
    expect(mocked.startService).not.toHaveBeenCalled();
  });
  it("运行中切模型失败回滚选中", async () => {
    runningStatus();
    serviceState.status = { state: "running", modelId: model.id, loadMs: 800, backend: "internal" };
    serviceState.selectedModel = model.id;
    mocked.startService.mockReturnValue(
      fakeCommand({ status: "error", error: { kind: "Internal", message: "boom" } }) as never,
    );

    await selectModel("qwen3-0.6b-int8");

    expect(serviceState.selectedModel).toBe(model.id);
    expect(mockedToast.error).toHaveBeenCalled();
  });
  it("切换中重复点选直接忽略", async () => {
    serviceState.switching = true;

    await selectModel("qwen3-0.6b-int8");

    expect(serviceState.selectedModel).toBeNull();
    expect(mocked.stopService).not.toHaveBeenCalled();
    expect(mocked.startService).not.toHaveBeenCalled();
  });
  it("录制中切换设备被拦截", async () => {
    serviceState.recording = true;
    serviceState.selectedDevice = device.id;

    await selectDevice("1");

    expect(serviceState.selectedDevice).toBe(device.id);
    expect(mocked.updateConfig).not.toHaveBeenCalled();
  });
  it("完整测试链路回写结果", async () => {
    runningStatus();
    serviceState.status = { state: "running", modelId: model.id, loadMs: 800, backend: "internal" };
    serviceState.selectedDevice = device.id;

    await startTestRecording();
    expect(serviceState.recording).toBe(true);
    expect(serviceState.result).toBeNull();

    await stopTestRecording();

    expect(serviceState.recording).toBe(false);
    expect(serviceState.recognizing).toBe(false);
    expect(serviceState.result?.text).toBe("你好");
    expect(serviceState.result?.fileName).toBe("a.wav");
    // 同一内核：成功结果记入会话历史（测试与快捷键两路共用）
    expect(serviceState.history).toHaveLength(1);
    expect(serviceState.history[0]?.text).toBe("你好");
  });
  it("服务未运行时不开始录制", async () => {
    serviceState.selectedDevice = device.id;

    await startTestRecording();

    expect(mocked.startRecording).not.toHaveBeenCalled();
  });
  it("转写失败时报错且不回写结果", async () => {
    runningStatus();
    serviceState.status = { state: "running", modelId: model.id, loadMs: 800, backend: "internal" };
    serviceState.selectedDevice = device.id;
    mocked.transcribeFile.mockReturnValue(
      fakeCommand({ status: "error", error: { kind: "Internal", message: "boom" } }) as never,
    );

    await startTestRecording();
    await stopTestRecording();

    expect(serviceState.result).toBeNull();
    expect(serviceState.recognizing).toBe(false);
    expect(mockedToast.error).toHaveBeenCalled();
  });
  it("转写失败时不记入会话历史", async () => {
    runningStatus();
    serviceState.status = { state: "running", modelId: model.id, loadMs: 800, backend: "internal" };
    serviceState.selectedDevice = device.id;
    mocked.transcribeFile.mockReturnValue(
      fakeCommand({ status: "error", error: { kind: "Internal", message: "boom" } }) as never,
    );

    await startTestRecording();
    await stopTestRecording();

    expect(serviceState.history).toHaveLength(0);
  });
  it("转写忙时提示稍候而非报失败", async () => {
    runningStatus();
    serviceState.status = { state: "running", modelId: model.id, loadMs: 800, backend: "internal" };
    serviceState.selectedDevice = device.id;
    mocked.transcribeFile.mockReturnValue(
      fakeCommand({
        status: "error",
        error: { kind: "Internal", message: TRANSCRIBE_BUSY_MESSAGE },
      }) as never,
    );

    await startTestRecording();
    await stopTestRecording();

    expect(mockedToast.warning).toHaveBeenCalledWith(m.service_recognize_busy());
    expect(mockedToast.error).not.toHaveBeenCalled();
    expect(serviceState.history).toHaveLength(0);
  });
  it("忙判定只认忙字面量", () => {
    expect(isTranscribeBusyFailure(TRANSCRIBE_BUSY_MESSAGE)).toBe(true);
    expect(isTranscribeBusyFailure(`wrap: ${TRANSCRIBE_BUSY_MESSAGE}`)).toBe(true);
    expect(isTranscribeBusyFailure("service is not running")).toBe(false);
    expect(isTranscribeBusyFailure(null)).toBe(false);
  });
  it("取消判定只认取消字面量", () => {
    expect(isTranscribeCancelledFailure(TRANSCRIBE_CANCELLED_MESSAGE)).toBe(true);
    expect(isTranscribeCancelledFailure(`wrap: ${TRANSCRIBE_CANCELLED_MESSAGE}`)).toBe(true);
    expect(isTranscribeCancelledFailure(TRANSCRIBE_BUSY_MESSAGE)).toBe(false);
    expect(isTranscribeCancelledFailure(null)).toBe(false);
  });
});
