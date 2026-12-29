// 服务 hook 单测：识别记录与统计。

import { beforeEach, describe, expect, it, vi } from "vitest";
import {
  SERVICE_HISTORY_FILTER_STORAGE_KEY,
  filterHistoryByKind,
  isServiceHistoryFilter,
  loadServiceHistoryFilter,
  saveServiceHistoryFilter,
  serviceState,
  startTestRecording,
  stopTestRecording,
  summarizeHistory,
} from "#libs/hooks/service.svelte";
import { configState } from "#libs/hooks/config.svelte";
import {
  device,
  historyRecord,
  model,
  resetServiceTestEnv,
  runningStatus,
  stubFilterStorage,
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

beforeEach(() => {
  resetServiceTestEnv({ serviceState, configState });
});

describe("识别记录与统计", () => {
  it("会话历史超限截尾，最新在前", async () => {
    runningStatus();
    serviceState.status = { state: "running", modelId: model.id, loadMs: 800, backend: "internal" };
    serviceState.selectedDevice = device.id;
    serviceState.history = Array.from({ length: 100 }, (_, index) => ({
      text: `旧${index}`,
      audioSec: 1,
      inferMs: 100,
      fileName: `old-${index}.wav`,
      id: index + 1,
      at: index,
      kind: "voice" as const,
      output: null,
      segments: [],
      spokenPinyin: "",
      directiveHit: false,
      directiveName: "",
    }));

    await startTestRecording();
    await stopTestRecording();

    expect(serviceState.history).toHaveLength(100);
    expect(serviceState.history[0]?.text).toBe("你好");
  });
  it("历史统计：空历史归零", () => {
    expect(summarizeHistory([])).toEqual({ count: 0, totalChars: 0, avgInferMs: null });
  });
  it("历史统计：条数、字符总数与推理耗时均值", () => {
    const stats = summarizeHistory([
      {
        text: "你好",
        audioSec: 2,
        inferMs: 1000,
        fileName: "a.wav",
        id: 1,
        at: 1,
        kind: "voice",
        output: null,
        segments: [],
        spokenPinyin: "",
        directiveHit: false,
        directiveName: "",
      },
      {
        text: "世界！",
        audioSec: 3,
        inferMs: 3000,
        fileName: "b.wav",
        id: 2,
        at: 2,
        kind: "directive",
        output: null,
        segments: [],
        spokenPinyin: "",
        directiveHit: false,
        directiveName: "",
      },
    ]);

    expect(stats).toEqual({ count: 2, totalChars: 5, avgInferMs: 2000 });
  });
  it("非法取值不被接受", () => {
    expect(isServiceHistoryFilter("all")).toBe(true);
    expect(isServiceHistoryFilter("voice")).toBe(true);
    expect(isServiceHistoryFilter("directive")).toBe(true);
    expect(isServiceHistoryFilter("nope")).toBe(false);
    expect(isServiceHistoryFilter(null)).toBe(false);
    expect(isServiceHistoryFilter(undefined)).toBe(false);
  });
  it("读写走 localStorage，脏数据回落全部", () => {
    stubFilterStorage();
    expect(loadServiceHistoryFilter()).toBe("all");
    saveServiceHistoryFilter("voice");
    expect(loadServiceHistoryFilter()).toBe("voice");
    saveServiceHistoryFilter("directive");
    expect(loadServiceHistoryFilter()).toBe("directive");
    localStorage.setItem(SERVICE_HISTORY_FILTER_STORAGE_KEY, "nope");
    expect(loadServiceHistoryFilter()).toBe("all");
  });
  it("按来源过滤，all 不过滤", () => {
    const records = [
      historyRecord({ id: 1, kind: "voice" }),
      historyRecord({ id: 2, kind: "directive" }),
    ];
    expect(filterHistoryByKind(records, "all")).toHaveLength(2);
    expect(filterHistoryByKind(records, "voice").map((record) => record.id)).toEqual([1]);
    expect(filterHistoryByKind(records, "directive").map((record) => record.id)).toEqual([2]);
    expect(filterHistoryByKind([], "voice")).toHaveLength(0);
  });
});
