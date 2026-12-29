import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { cleanup, render, screen, waitFor } from "@testing-library/svelte";
import commands from "#libs/commands";
import type { IndicatorSnapshot } from "#libs/commands/types";
import Page from "../../../../routes/indicator/+page.svelte";

vi.mock("#libs/commands", () => ({
  default: { indicatorSnapshot: vi.fn(), indicatorOverlayReady: vi.fn() },
}));

const mockedSnapshot = vi.mocked(commands.indicatorSnapshot);
const mockedReady = vi.mocked(commands.indicatorOverlayReady);

function snapshot(partial: Partial<IndicatorSnapshot> = {}): IndicatorSnapshot {
  return {
    activity: "idle",
    level: 0,
    overlay_available: true,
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

function stubSnapshot(data: IndicatorSnapshot): void {
  mockedSnapshot.mockReturnValue({
    result: () => Promise.resolve({ status: "ok", data }),
  } as never);
}

beforeEach(() => {
  vi.clearAllMocks();
  mockedReady.mockReturnValue({
    result: () => Promise.resolve({ status: "ok", data: null }),
  } as never);
});

afterEach(() => {
  cleanup();
});

describe("悬浮指示页", () => {
  it("首帧拉取快照并渲染后上报就绪", async () => {
    stubSnapshot(snapshot({ activity: "recording", level: 0.7 }));
    render(Page);

    await waitFor(() => {
      expect(screen.getByText("Listening…")).not.toBeNull();
      expect(mockedReady).toHaveBeenCalledOnce();
    });
    expect(mockedSnapshot).toHaveBeenCalled();
  });

  it("不透明快照为窗口与容器铺石墨底色", async () => {
    stubSnapshot(snapshot({ activity: "recognizing", opaque: true }));
    const { container } = render(Page);

    await waitFor(() => {
      expect(screen.getByText("Recognizing text…")).not.toBeNull();
    });
    const main = container.querySelector("main");
    expect(main?.className).toContain("bg-hud-surface-solid");
    expect(screen.getByRole("status").className).toContain("rounded-none");
  });

  it("快照样式应用到透明悬浮胶囊", async () => {
    stubSnapshot(
      snapshot({
        activity: "recording",
        accent: "emerald",
        opacity: 80,
        shape: "square",
        theme: "light",
        border: false,
      }),
    );
    const { container } = render(Page);

    await waitFor(() => {
      expect(screen.getByText("Listening…")).not.toBeNull();
    });
    const pill = screen.getByRole("status");
    expect(pill.getAttribute("data-hud-accent")).toBe("emerald");
    expect(pill.getAttribute("data-hud-theme")).toBe("light");
    expect(pill.getAttribute("style")).toContain("--hud-opacity: 80%");
    expect(pill.className).toContain("rounded-none");
    expect(pill.className).not.toContain("bg-hud-surface-solid");
    expect(pill.className).not.toContain("border-hud-border");
    expect(container.querySelector("main")?.getAttribute("data-hud-theme")).toBe("light");
  });

  it("识别态按快照场景显示指令识别文案", async () => {
    stubSnapshot(
      snapshot({
        activity: "recognizing",
        recognizing_kind: "directive",
      }),
    );
    render(Page);

    await waitFor(() => {
      expect(screen.getByText("Recognizing directive…")).not.toBeNull();
    });
  });

  it("快照为执行态时显示正在执行指令", async () => {
    stubSnapshot(snapshot({ activity: "executing_directive" }));
    render(Page);

    await waitFor(() => {
      expect(screen.getByText("Executing directive…")).not.toBeNull();
    });
  });

  it("通知态显示收录结果文案", async () => {
    stubSnapshot(
      snapshot({
        activity: "notice",
        notice: { kind: "quick_lexicon", text: "成长、权力" },
      }),
    );
    render(Page);

    await waitFor(() => {
      expect(screen.getByText("Collected: 成长、权力")).not.toBeNull();
    });
  });

  it("指令通知态显示指令执行文案", async () => {
    stubSnapshot(
      snapshot({
        activity: "notice",
        notice: { kind: "directive", text: "打开记事本" },
      }),
    );
    render(Page);

    await waitFor(() => {
      expect(screen.getByText("Executed: 打开记事本")).not.toBeNull();
    });
  });

  it("跟随系统主题解析为实际深浅并同时作用于页面与胶囊", async () => {
    stubSnapshot(snapshot({ activity: "recording", theme: "system" }));
    const { container } = render(Page);

    await waitFor(() => {
      expect(screen.getByText("Listening…")).not.toBeNull();
    });
    const resolved = container.querySelector("main")?.getAttribute("data-hud-theme");
    expect(["light", "dark"]).toContain(resolved);
    expect(screen.getByRole("status").getAttribute("data-hud-theme")).toBe(resolved);
  });

  it("空闲快照不渲染指示但照常上报就绪", async () => {
    stubSnapshot(snapshot({ activity: "idle" }));
    render(Page);

    await waitFor(() => {
      expect(mockedReady).toHaveBeenCalledOnce();
    });
    expect(screen.queryByRole("status")).toBeNull();
  });
});
