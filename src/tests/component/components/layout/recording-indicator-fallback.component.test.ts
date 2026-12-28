import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { cleanup, render, screen, waitFor } from "@testing-library/svelte";
import { tick } from "svelte";
import commands from "#libs/commands";
import type {
  IndicatorAccent,
  IndicatorShape,
  IndicatorSnapshot,
  IndicatorTheme,
} from "#libs/commands/types";
import Component from "../../../../components/layout/recording-indicator-fallback.svelte";

const configStateMock = vi.hoisted(() => ({
  showRecordingIndicator: true,
  indicatorPosition: "bottom" as "top" | "bottom",
  indicatorMargin: 64,
  indicatorAccent: "signal_red" as IndicatorAccent,
  indicatorOpacity: 75,
  indicatorShape: "pill" as IndicatorShape,
  indicatorTheme: "dark" as IndicatorTheme,
  indicatorBorder: true,
}));
const serviceStateMock = vi.hoisted(() => ({
  recording: false,
  recognizing: false,
}));

vi.mock("#libs/hooks/config.svelte", () => ({
  configValue: (key: string, fallback: unknown) => {
    if (key === "show_recording_indicator") return configStateMock.showRecordingIndicator;
    if (key === "indicator_position") return configStateMock.indicatorPosition;
    if (key === "indicator_margin") return configStateMock.indicatorMargin;
    if (key === "indicator_accent") return configStateMock.indicatorAccent;
    if (key === "indicator_opacity") return configStateMock.indicatorOpacity;
    if (key === "indicator_shape") return configStateMock.indicatorShape;
    if (key === "indicator_theme") return configStateMock.indicatorTheme;
    if (key === "indicator_border") return configStateMock.indicatorBorder;
    return fallback;
  },
}));

vi.mock("#libs/hooks/service.svelte", () => ({
  serviceState: serviceStateMock,
}));

vi.mock("#libs/commands", () => ({
  default: { indicatorSnapshot: vi.fn() },
}));

const mockedSnapshot = vi.mocked(commands.indicatorSnapshot);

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

function stubSnapshot(data: IndicatorSnapshot): void {
  mockedSnapshot.mockReturnValue({
    result: () => Promise.resolve({ status: "ok", data }),
  } as never);
}

beforeEach(() => {
  vi.clearAllMocks();
  configStateMock.showRecordingIndicator = true;
  configStateMock.indicatorPosition = "bottom";
  configStateMock.indicatorMargin = 64;
  configStateMock.indicatorAccent = "signal_red";
  configStateMock.indicatorOpacity = 75;
  configStateMock.indicatorShape = "pill";
  configStateMock.indicatorTheme = "dark";
  configStateMock.indicatorBorder = true;
  serviceStateMock.recording = false;
  serviceStateMock.recognizing = false;
});

afterEach(() => {
  cleanup();
});

describe("主窗口兜底指示", () => {
  it("悬浮窗不可用且录音中时按默认底部 64px 居中显示", async () => {
    serviceStateMock.recording = true;
    stubSnapshot(snapshot({ activity: "recording", level: 0.4 }));
    render(Component);

    await waitFor(() => {
      expect(screen.getByText("Listening…")).not.toBeNull();
    });
    const wrapper = screen.getByRole("status").parentElement;
    expect(wrapper?.className).toContain("pointer-events-none");
    expect(wrapper?.className).toContain("fixed");
    expect(wrapper?.className).toContain("left-1/2");
    expect(wrapper?.className).toContain("-translate-x-1/2");
    expect(wrapper?.className).toContain("z-50");
    expect(wrapper?.style.bottom).toBe("64px");
    expect(wrapper?.style.top).toBe("");
  });

  it("悬浮窗位置与间距设置作用于主窗口兜底指示", async () => {
    configStateMock.indicatorPosition = "top";
    configStateMock.indicatorMargin = 120;
    serviceStateMock.recording = true;
    stubSnapshot(snapshot({ activity: "recording", level: 0.4 }));
    render(Component);

    await waitFor(() => {
      expect(screen.getByText("Listening…")).not.toBeNull();
    });
    const wrapper = screen.getByRole("status").parentElement;
    expect(wrapper?.style.top).toBe("120px");
    expect(wrapper?.style.bottom).toBe("");
  });

  it("浮窗样式设置作用于主窗口兜底指示", async () => {
    configStateMock.indicatorAccent = "amber";
    configStateMock.indicatorOpacity = 80;
    configStateMock.indicatorShape = "rounded";
    configStateMock.indicatorTheme = "light";
    configStateMock.indicatorBorder = false;
    serviceStateMock.recording = true;
    stubSnapshot(snapshot({ activity: "recording", level: 0.4 }));
    render(Component);

    await waitFor(() => {
      expect(screen.getByText("Listening…")).not.toBeNull();
    });
    const pill = screen.getByRole("status");
    expect(pill.getAttribute("data-hud-accent")).toBe("amber");
    expect(pill.getAttribute("data-hud-theme")).toBe("light");
    expect(pill.getAttribute("style")).toContain("--hud-opacity: 80%");
    expect(pill.className).toContain("rounded-[12px]");
    expect(pill.className).not.toContain("border-hud-border");
  });

  it("识别中且悬浮窗不可用时显示识别态", async () => {
    serviceStateMock.recognizing = true;
    stubSnapshot(snapshot({ activity: "recognizing", overlay_available: false }));
    render(Component);

    await waitFor(() => {
      expect(screen.getByText("Recognizing text…")).not.toBeNull();
    });
  });

  it("指令识别时主窗口兜底显示指令文案", async () => {
    serviceStateMock.recognizing = true;
    stubSnapshot(
      snapshot({
        activity: "recognizing",
        recognizing_kind: "directive",
        overlay_available: false,
      }),
    );
    render(Component);

    await waitFor(() => {
      expect(screen.getByText("Recognizing directive…")).not.toBeNull();
    });
  });

  it("悬浮窗可用时不显示兜底", async () => {
    serviceStateMock.recording = true;
    stubSnapshot(snapshot({ activity: "recording", overlay_available: true }));
    render(Component);

    await waitFor(() => {
      expect(mockedSnapshot).toHaveBeenCalled();
    });
    await tick();
    expect(screen.queryByRole("status")).toBeNull();
  });

  it("关闭录制指示开关时不轮询也不显示", async () => {
    configStateMock.showRecordingIndicator = false;
    serviceStateMock.recording = true;
    stubSnapshot(snapshot({ activity: "recording", overlay_available: false }));
    render(Component);

    await tick();
    expect(mockedSnapshot).not.toHaveBeenCalled();
    expect(screen.queryByRole("status")).toBeNull();
  });

  it("空闲时不轮询", async () => {
    stubSnapshot(snapshot({ activity: "recording", overlay_available: false }));
    render(Component);

    await tick();
    expect(mockedSnapshot).not.toHaveBeenCalled();
    expect(screen.queryByRole("status")).toBeNull();
  });
});
