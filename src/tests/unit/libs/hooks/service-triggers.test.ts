// 服务 hook 单测：快捷键与触发。

import { beforeEach, describe, expect, it, vi } from "vitest";
import { m } from "#libs/i18n/paraglide/messages";
import commands from "#libs/commands";
import { toast } from "#libs/utils/toast";
import type { Directive } from "#libs/commands/types";
import type { AppConfig } from "#libs/hooks/config.svelte";
import type { FakeResult } from "./fixtures/service-test-fixtures";
import {
  handleDirectiveTrigger,
  handleQuickLexiconTrigger,
  handleShortcutTrigger,
  serviceState,
} from "#libs/hooks/service.svelte";
import { configState } from "#libs/hooks/config.svelte";
import {
  device,
  fakeCommand,
  findDirectiveByPinyinMock,
  gotoMock,
  lexiconStateMock,
  model,
  pendingCommand,
  refreshDirectivesMock,
  refreshLexiconMock,
  resetServiceTestEnv,
  runningStatus,
  suggestDirectivePinyinMock,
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

function runningService(): void {
  runningStatus();
  serviceState.status = { state: "running", modelId: model.id, loadMs: 800, backend: "internal" };
}

function workLexicon(): void {
  lexiconStateMock.value = {
    version: 1,
    groups: [
      { id: "global", name: "", is_global: true },
      { id: "g-work", name: "工作", is_global: false },
    ],
    entries: [],
    active_group_ids: ["g-work"],
  };
  configState.value = { quick_lexicon_group: "g-work" } as AppConfig;
}

function runningRecording(): void {
  runningStatus();
  serviceState.status = { state: "running", modelId: model.id, loadMs: 800, backend: "internal" };
  serviceState.selectedDevice = device.id;
  serviceState.recording = true;
}

describe("快捷键与触发", () => {
  it("快捷键空闲时直接开始录制，不切页面不抢焦点", async () => {
    runningStatus();
    serviceState.selectedDevice = device.id;

    await handleShortcutTrigger();

    expect(gotoMock).not.toHaveBeenCalled();
    expect(mocked.startRecording).toHaveBeenCalledWith(device.id);
    expect(serviceState.recording).toBe(true);
  });
  it("快捷键热路径只同步状态不拉模型设备清单", async () => {
    runningStatus();
    serviceState.status = { state: "running", modelId: model.id, loadMs: 800, backend: "internal" };
    serviceState.models = [model];
    serviceState.selectedModel = model.id;
    serviceState.selectedDevice = device.id;

    await handleShortcutTrigger();

    expect(mocked.listModels).not.toHaveBeenCalled();
    expect(mocked.listInputDevices).not.toHaveBeenCalled();
    expect(mocked.serviceStatus).toHaveBeenCalled();
    expect(mocked.startRecording).toHaveBeenCalledWith(device.id);
  });
  it("快捷键冷启动补齐默认选中后再录制", async () => {
    runningStatus();

    await handleShortcutTrigger();

    expect(mocked.listModels).toHaveBeenCalled();
    expect(serviceState.selectedModel).toBe(model.id);
    expect(serviceState.selectedDevice).toBe(device.id);
    expect(mocked.startRecording).toHaveBeenCalledWith(device.id);
  });
  it("快捷键录制中按第二次停止转写并输出", async () => {
    runningStatus();
    serviceState.status = { state: "running", modelId: model.id, loadMs: 800, backend: "internal" };
    serviceState.selectedDevice = device.id;
    serviceState.recording = true;

    await handleShortcutTrigger();

    expect(serviceState.recording).toBe(false);
    expect(serviceState.result?.text).toBe("你好");
    expect(mocked.outputText).toHaveBeenCalledWith("你好");
    expect(mockedToast.warning).not.toHaveBeenCalled();
    expect(serviceState.history[0]).toMatchObject({ text: "你好", kind: "voice" });
    // 实际投递通道回填历史：默认 mock 走剪贴板无降级
    expect(serviceState.history[0]).toMatchObject({ output: "clipboard" });
  });
  it("快捷键降级输出时提示用户", async () => {
    runningStatus();
    serviceState.status = { state: "running", modelId: model.id, loadMs: 800, backend: "internal" };
    serviceState.selectedDevice = device.id;
    serviceState.recording = true;
    mocked.outputText.mockReturnValue(
      fakeCommand({
        status: "ok",
        data: { via: "clipboard", fallback: true, reason: "injection_fallback" },
      }) as never,
    );

    await handleShortcutTrigger();

    expect(mockedToast.warning).toHaveBeenCalledWith(m.service_output_fallback());
    // 降级后实际通道为剪贴板，回填历史而非配置值
    expect(serviceState.history[0]).toMatchObject({ output: "clipboard" });
  });
  it("无可输入焦点时提示已存入剪贴板", async () => {
    runningStatus();
    serviceState.status = { state: "running", modelId: model.id, loadMs: 800, backend: "internal" };
    serviceState.selectedDevice = device.id;
    serviceState.recording = true;
    mocked.outputText.mockReturnValue(
      fakeCommand({
        status: "ok",
        data: { via: "clipboard", fallback: true, reason: "no_editable_focus" },
      }) as never,
    );

    await handleShortcutTrigger();

    expect(mockedToast.warning).toHaveBeenCalledWith(m.service_output_no_focus());
  });
  it("快捷键识别中直接忽略", async () => {
    serviceState.recognizing = true;

    await handleShortcutTrigger();

    expect(mocked.stopRecording).not.toHaveBeenCalled();
    expect(gotoMock).not.toHaveBeenCalled();
  });
  it("快捷键服务未运行时不做任何事", async () => {
    serviceState.selectedDevice = device.id;

    await handleShortcutTrigger();

    expect(gotoMock).not.toHaveBeenCalled();
    expect(mocked.startRecording).not.toHaveBeenCalled();
  });
  it("语音启动中重复触发只启动一次并阻塞指令键", async () => {
    runningStatus();
    serviceState.selectedDevice = device.id;
    let resolveStart!: (value: FakeResult) => void;
    const start = new Promise<FakeResult>((resolve) => {
      resolveStart = resolve;
    });
    mocked.startRecording.mockReturnValue(pendingCommand(start) as never);

    const first = handleShortcutTrigger();
    await vi.waitFor(() => {
      expect(mocked.startRecording).toHaveBeenCalledTimes(1);
    });
    await handleShortcutTrigger();
    await handleDirectiveTrigger();
    expect(mocked.startRecording).toHaveBeenCalledTimes(1);

    resolveStart({ status: "ok", data: null });
    await first;
    expect(serviceState.recording).toBe(true);
  });
  it("运行中有写入时刷新并提示", async () => {
    runningService();
    workLexicon();
    mocked.quickAddSelectionToLexicon.mockReturnValue(
      fakeCommand({ status: "ok", data: { added: 2, skipped: 1 } }) as never,
    );

    await handleQuickLexiconTrigger();

    expect(mocked.quickAddSelectionToLexicon).toHaveBeenCalledOnce();
    expect(refreshLexiconMock).toHaveBeenCalledOnce();
    expect(mockedToast.success).toHaveBeenCalledWith(
      m.lexicon_quick_added({ count: 2, name: "工作" }),
    );
  });
  it("零写入时静默返回", async () => {
    runningService();
    workLexicon();

    await handleQuickLexiconTrigger();

    expect(mocked.quickAddSelectionToLexicon).toHaveBeenCalledOnce();
    expect(refreshLexiconMock).not.toHaveBeenCalled();
    expect(mockedToast.success).not.toHaveBeenCalled();
    expect(mockedToast.error).not.toHaveBeenCalled();
  });
  it("命令失败只上报不提示", async () => {
    runningService();
    workLexicon();
    const errorSpy = vi.spyOn(console, "error").mockImplementation(() => {});
    mocked.quickAddSelectionToLexicon.mockReturnValue(
      fakeCommand({ status: "error", error: { kind: "Internal", message: "boom" } }) as never,
    );

    await handleQuickLexiconTrigger();

    expect(refreshLexiconMock).not.toHaveBeenCalled();
    expect(mockedToast.success).not.toHaveBeenCalled();
    expect(mockedToast.error).not.toHaveBeenCalled();
    expect(errorSpy).toHaveBeenCalled();
    errorSpy.mockRestore();
  });
  it("服务未运行时直接忽略", async () => {
    serviceState.status = { state: "stopped", modelId: null, loadMs: null, backend: "internal" };

    await handleQuickLexiconTrigger();

    expect(mocked.quickAddSelectionToLexicon).not.toHaveBeenCalled();
  });
  it("录音中允许快捷收录，识别中忽略", async () => {
    runningService();
    workLexicon();
    serviceState.recording = true;
    mocked.quickAddSelectionToLexicon.mockReturnValue(
      fakeCommand({ status: "ok", data: { added: 0, skipped: 0 } }) as never,
    );

    await handleQuickLexiconTrigger();
    expect(mocked.quickAddSelectionToLexicon).toHaveBeenCalledTimes(1);

    serviceState.recording = false;
    serviceState.recognizing = true;
    await handleQuickLexiconTrigger();
    expect(mocked.quickAddSelectionToLexicon).toHaveBeenCalledTimes(1);
  });
  it("抓取未完成时语音输出等待前台锁", async () => {
    runningService();
    workLexicon();
    serviceState.selectedDevice = device.id;
    serviceState.recording = true;
    let resolveCapture!: (value: FakeResult) => void;
    const capture = new Promise<FakeResult>((resolve) => {
      resolveCapture = resolve;
    });
    mocked.quickAddSelectionToLexicon.mockReturnValue(pendingCommand(capture) as never);

    const captureFlow = handleQuickLexiconTrigger();
    await vi.waitFor(() => {
      expect(mocked.quickAddSelectionToLexicon).toHaveBeenCalledOnce();
    });
    const outputFlow = handleShortcutTrigger();
    await new Promise((resolve) => setTimeout(resolve, 0));
    expect(mocked.outputText).not.toHaveBeenCalled();

    resolveCapture({ status: "ok", data: { added: 0, skipped: 0 } });
    await captureFlow;
    await outputFlow;
    expect(mocked.outputText).toHaveBeenCalledWith("你好");
  });
  it("空闲时直接开始录制", async () => {
    runningStatus();
    serviceState.selectedDevice = device.id;

    await handleDirectiveTrigger();

    expect(mocked.startRecording).toHaveBeenCalledWith(device.id);
    expect(serviceState.recording).toBe(true);
  });
  it("录制中按第二次走原始文本转写并回放命中指令", async () => {
    runningRecording();
    suggestDirectivePinyinMock.mockResolvedValue("ni hao");
    findDirectiveByPinyinMock.mockReturnValue({ id: "d-1", name: "打开记事本" } as Directive);

    await handleDirectiveTrigger();

    expect(mocked.transcribeFileRaw).toHaveBeenCalledWith("/records/a.wav");
    expect(mocked.transcribeFile).not.toHaveBeenCalled();
    // 转写成功后先进入执行态再刷新/匹配；完成通知后 finally 仍调用 finish（后端为空操作）
    expect(mocked.beginDirectiveExecution).toHaveBeenCalledOnce();
    expect(mocked.beginDirectiveExecution.mock.invocationCallOrder[0]).toBeLessThan(
      refreshDirectivesMock.mock.invocationCallOrder[0],
    );
    expect(findDirectiveByPinyinMock).toHaveBeenCalled();
    expect(mocked.replayDirective).toHaveBeenCalledWith("d-1");
    expect(mocked.notifyDirectiveExecuted).toHaveBeenCalledWith("打开记事本");
    expect(mocked.finishDirectiveExecution).toHaveBeenCalledOnce();
    expect(serviceState.history[0]).toMatchObject({ text: "你好", kind: "directive" });
    // 指令展示字段回填：口语拼音、命中标记、命中指令名
    expect(serviceState.history[0]).toMatchObject({
      spokenPinyin: "ni hao",
      directiveHit: true,
      directiveName: "打开记事本",
    });
    expect(mockedToast.success).not.toHaveBeenCalled();
    expect(mockedToast.error).not.toHaveBeenCalled();
  });
  it("未命中时通过浮窗提示并收尾执行态", async () => {
    runningRecording();
    suggestDirectivePinyinMock.mockResolvedValue("ni hao");
    findDirectiveByPinyinMock.mockReturnValue(null);

    await handleDirectiveTrigger();

    expect(refreshDirectivesMock).toHaveBeenCalledOnce();
    expect(mocked.beginDirectiveExecution).toHaveBeenCalledOnce();
    expect(mocked.finishDirectiveExecution).toHaveBeenCalledOnce();
    expect(mocked.replayDirective).not.toHaveBeenCalled();
    expect(mocked.notifyDirectiveExecuted).not.toHaveBeenCalled();
    expect(mocked.notifyDirectiveMissed).toHaveBeenCalledWith("你好");
    // 未命中仍回填拼音与标记，供记录展示 `文本[拼音][未命中]`
    expect(serviceState.history[0]).toMatchObject({
      spokenPinyin: "ni hao",
      directiveHit: false,
      directiveName: "",
    });
    expect(mockedToast.success).not.toHaveBeenCalled();
    expect(mockedToast.error).not.toHaveBeenCalled();
    expect(mockedToast.warning).not.toHaveBeenCalled();
  });
  it("转写失败走内核提示且不回放", async () => {
    runningRecording();
    mocked.transcribeFileRaw.mockReturnValue(
      fakeCommand({ status: "error", error: { kind: "Internal", message: "boom" } }) as never,
    );

    await handleDirectiveTrigger();

    expect(mockedToast.error).toHaveBeenCalledWith(m.service_recognize_failed());
    expect(mocked.beginDirectiveExecution).not.toHaveBeenCalled();
    expect(mocked.finishDirectiveExecution).not.toHaveBeenCalled();
    expect(mocked.replayDirective).not.toHaveBeenCalled();
  });
  it("文本指令输出降级时沿用服务提示", async () => {
    runningRecording();
    findDirectiveByPinyinMock.mockReturnValue({ id: "d-1", name: "插入签名" } as Directive);
    mocked.replayDirective.mockReturnValue(
      fakeCommand({
        status: "ok",
        data: {
          executed: 0,
          output: { via: "clipboard", fallback: true, reason: "no_editable_focus" },
        },
      }) as never,
    );

    await handleDirectiveTrigger();

    expect(mockedToast.warning).toHaveBeenCalledWith(m.service_output_no_focus());
    expect(mocked.notifyDirectiveExecuted).toHaveBeenCalledWith("插入签名");
  });
  it("回放失败时提示", async () => {
    runningRecording();
    findDirectiveByPinyinMock.mockReturnValue({ id: "d-1" } as Directive);
    mocked.replayDirective.mockReturnValue(
      fakeCommand({ status: "error", error: { kind: "Internal", message: "boom" } }) as never,
    );

    await handleDirectiveTrigger();

    expect(mockedToast.error).toHaveBeenCalledWith(m.directives_replay_failed());
    expect(mocked.beginDirectiveExecution).toHaveBeenCalledOnce();
    expect(mocked.finishDirectiveExecution).toHaveBeenCalledOnce();
    expect(mocked.notifyDirectiveExecuted).not.toHaveBeenCalled();
  });
  it("完成通知接口失败时仍收尾执行态", async () => {
    runningRecording();
    findDirectiveByPinyinMock.mockReturnValue({ id: "d-1", name: "打开记事本" } as Directive);
    mocked.notifyDirectiveExecuted.mockReturnValue(
      fakeCommand({ status: "error", error: { kind: "Internal", message: "boom" } }) as never,
    );

    await handleDirectiveTrigger();

    expect(mocked.finishDirectiveExecution).toHaveBeenCalledOnce();
  });
  it("指令执行期间忽略语音快捷键", async () => {
    runningRecording();
    suggestDirectivePinyinMock.mockResolvedValue("ni hao");
    findDirectiveByPinyinMock.mockReturnValue({ id: "d-1", name: "打开记事本" } as Directive);
    let resolveReplay!: (value: FakeResult) => void;
    const replay = new Promise<FakeResult>((resolve) => {
      resolveReplay = resolve;
    });
    mocked.replayDirective.mockReturnValue(pendingCommand(replay) as never);

    const directiveFlow = handleDirectiveTrigger();
    await vi.waitFor(() => {
      expect(mocked.replayDirective).toHaveBeenCalledOnce();
    });
    await handleShortcutTrigger();
    expect(mocked.startRecording).not.toHaveBeenCalled();
    expect(serviceState.recording).toBe(false);

    resolveReplay({ status: "ok", data: { executed: 4, output: null } });
    await directiveFlow;
  });
  it("服务未运行时直接忽略", async () => {
    serviceState.status = { state: "stopped", modelId: null, loadMs: null, backend: "internal" };

    await handleDirectiveTrigger();

    expect(mocked.startRecording).not.toHaveBeenCalled();
    expect(mocked.transcribeFileRaw).not.toHaveBeenCalled();
    expect(mocked.replayDirective).not.toHaveBeenCalled();
    expect(mocked.beginDirectiveExecution).not.toHaveBeenCalled();
    expect(mocked.finishDirectiveExecution).not.toHaveBeenCalled();
  });
});
