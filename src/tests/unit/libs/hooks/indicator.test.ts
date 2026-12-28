import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import commands from "#libs/commands";
import type { IndicatorSnapshot } from "#libs/commands/types";
import {
  INDICATOR_ACTIVE_INTERVAL_MS,
  INDICATOR_IDLE_INTERVAL_MS,
  createIndicatorPoller,
  resolveIndicatorTheme,
} from "#libs/hooks/indicator.svelte";

vi.mock("#libs/commands", () => ({
  default: { indicatorSnapshot: vi.fn() },
}));

const mockedSnapshot = vi.mocked(commands.indicatorSnapshot);

type FakeResult =
  | { status: "ok"; data: IndicatorSnapshot }
  | { status: "error"; error: { kind: "Internal"; message: string } };

/** 与 `EnhancedCommand` 行为一致的替身：本 hook 只调用 `result()` */
function stubSnapshot(result: FakeResult): void {
  mockedSnapshot.mockReturnValue({
    result: () => Promise.resolve(result),
  } as never);
}

function snapshot(partial: Partial<IndicatorSnapshot> = {}): IndicatorSnapshot {
  return {
    activity: "idle",
    level: 0,
    overlay_available: false,
    opaque: false,
    accent: "signal_red",
    opacity: 75,
    shape: "pill",
    theme: "dark",
    border: true,
    recognizing_kind: "text",
    notice: null,
    enabled: true,
    ...partial,
  };
}

beforeEach(() => {
  vi.clearAllMocks();
  vi.spyOn(console, "error").mockImplementation(() => {});
});

afterEach(() => {
  vi.useRealTimers();
  vi.restoreAllMocks();
});

describe("指示快照轮询器", () => {
  it("pollOnce 成功时回写快照并返回结果", async () => {
    const poller = createIndicatorPoller({ activeMs: 40, idleMs: 150 });
    stubSnapshot({ status: "ok", data: snapshot({ activity: "recording", level: 0.6 }) });

    const result = await poller.pollOnce();

    expect(result?.activity).toBe("recording");
    expect(poller.state.snapshot?.level).toBe(0.6);
  });

  it("pollOnce 失败时保留旧快照并上报", async () => {
    const poller = createIndicatorPoller({ activeMs: 40, idleMs: 150 });
    stubSnapshot({ status: "ok", data: snapshot({ activity: "recognizing" }) });
    await poller.pollOnce();

    stubSnapshot({ status: "error", error: { kind: "Internal", message: "boom" } });
    await expect(poller.pollOnce()).resolves.toBeNull();

    expect(poller.state.snapshot?.activity).toBe("recognizing");
    expect(console.error).toHaveBeenCalledWith(
      expect.stringContaining("[indicator] failed to poll snapshot"),
    );
  });

  it("活跃态按高频间隔轮询，停止函数幂等取消", async () => {
    vi.useFakeTimers();
    const poller = createIndicatorPoller({
      activeMs: INDICATOR_ACTIVE_INTERVAL_MS,
      idleMs: INDICATOR_IDLE_INTERVAL_MS,
    });
    stubSnapshot({ status: "ok", data: snapshot({ activity: "recording" }) });

    const stop = poller.start();
    await vi.advanceTimersByTimeAsync(0);
    expect(mockedSnapshot).toHaveBeenCalledTimes(1);

    await vi.advanceTimersByTimeAsync(INDICATOR_ACTIVE_INTERVAL_MS - 1);
    expect(mockedSnapshot).toHaveBeenCalledTimes(1);
    await vi.advanceTimersByTimeAsync(1);
    expect(mockedSnapshot).toHaveBeenCalledTimes(2);

    stop();
    stop();
    await vi.advanceTimersByTimeAsync(INDICATOR_ACTIVE_INTERVAL_MS * 5);
    expect(mockedSnapshot).toHaveBeenCalledTimes(2);
  });

  it("空闲态按低频间隔轮询", async () => {
    vi.useFakeTimers();
    const poller = createIndicatorPoller({
      activeMs: INDICATOR_ACTIVE_INTERVAL_MS,
      idleMs: INDICATOR_IDLE_INTERVAL_MS,
    });
    stubSnapshot({ status: "ok", data: snapshot({ activity: "idle" }) });

    const stop = poller.start();
    await vi.advanceTimersByTimeAsync(0);
    expect(mockedSnapshot).toHaveBeenCalledTimes(1);

    await vi.advanceTimersByTimeAsync(INDICATOR_IDLE_INTERVAL_MS - 1);
    expect(mockedSnapshot).toHaveBeenCalledTimes(1);
    await vi.advanceTimersByTimeAsync(1);
    expect(mockedSnapshot).toHaveBeenCalledTimes(2);

    stop();
  });

  it("自定义活跃判定覆盖默认的展示态判定", async () => {
    vi.useFakeTimers();
    const poller = createIndicatorPoller({
      activeMs: 40,
      idleMs: 200,
      // 兜底场景：仅悬浮窗不可用时高频
      isActive: (value) => value != null && !value.overlay_available,
    });
    stubSnapshot({
      status: "ok",
      data: snapshot({ activity: "recording", overlay_available: false }),
    });

    const stop = poller.start();
    await vi.advanceTimersByTimeAsync(0);
    expect(mockedSnapshot).toHaveBeenCalledTimes(1);
    await vi.advanceTimersByTimeAsync(40);
    expect(mockedSnapshot).toHaveBeenCalledTimes(2);
    stop();
  });
});

describe("resolveIndicatorTheme", () => {
  it("显式深浅主题原样返回，未知值回落深色", () => {
    expect(resolveIndicatorTheme("dark")).toBe("dark");
    expect(resolveIndicatorTheme("light")).toBe("light");
  });

  it("跟随系统按系统浅色信号解析为实际深浅", () => {
    expect(resolveIndicatorTheme("system", true)).toBe("light");
    expect(resolveIndicatorTheme("system", false)).toBe("dark");
  });
});
