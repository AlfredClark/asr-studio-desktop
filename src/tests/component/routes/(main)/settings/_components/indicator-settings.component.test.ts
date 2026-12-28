import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { cleanup, render, screen, waitFor } from "@testing-library/svelte";
import userEvent from "@testing-library/user-event";
import type {
  IndicatorAccent,
  IndicatorPosition,
  IndicatorShape,
  IndicatorTheme,
} from "#libs/commands/types";
import Component from "../../../../../../routes/(main)/settings/_components/indicator-settings.svelte";

// jsdom 缺少指针捕获与滚动 API，bits-ui 下拉用得到，仅在本文件内就地补齐。
if (!Element.prototype.hasPointerCapture) {
  Element.prototype.hasPointerCapture = () => false;
  Element.prototype.setPointerCapture = () => {};
  Element.prototype.releasePointerCapture = () => {};
}
if (!Element.prototype.scrollIntoView) {
  Element.prototype.scrollIntoView = () => {};
}
if (typeof ResizeObserver === "undefined") {
  globalThis.ResizeObserver = class {
    observe(): void {}
    unobserve(): void {}
    disconnect(): void {}
  } as unknown as typeof ResizeObserver;
}

// 纯替身：分组依赖的外部状态（后端配置、提示）全部 mock，
// 只验证浮窗设置分组的接线逻辑——选项渲染、显隐、切换调用与成功/失败分支。
const updateConfigMock = vi.hoisted(() => vi.fn());
const toastMocks = vi.hoisted(() => ({
  success: vi.fn(),
  error: vi.fn(),
}));
const configStateMock = vi.hoisted(() => ({
  value: {
    show_recording_indicator: true,
    show_quick_lexicon_notice: true,
    show_directive_notice: true,
    quick_lexicon_notice_duration_ms: 2000,
    indicator_position: "bottom",
    indicator_margin: 64,
    indicator_accent: "signal_red",
    indicator_opacity: 75,
    indicator_shape: "pill",
    indicator_theme: "dark",
    indicator_border: true,
  },
}));
const configValueMock = vi.hoisted(() => (key: string, fallback: unknown) => {
  const state = configStateMock.value as unknown as Record<string, unknown> | null;
  return state?.[key] ?? fallback;
});

vi.mock("#libs/hooks/config.svelte", () => ({
  configState: configStateMock,
  configValue: configValueMock,
  updateConfig: updateConfigMock,
}));

vi.mock("#libs/utils/toast", () => ({ toast: toastMocks }));

afterEach(() => {
  cleanup();
  // bits-ui 下拉打开时给 body 加滚动锁定样式，jsdom 内卸载后不会自动还原，
  // 这里手动清理，避免泄漏到后续用例导致点击被 pointer-events 拦截。
  document.body.removeAttribute("style");
});

beforeEach(() => {
  vi.clearAllMocks();
  configStateMock.value = {
    show_recording_indicator: true,
    show_quick_lexicon_notice: true,
    show_directive_notice: true,
    quick_lexicon_notice_duration_ms: 2000,
    indicator_position: "bottom",
    indicator_margin: 64,
    indicator_accent: "signal_red",
    indicator_opacity: 75,
    indicator_shape: "pill",
    indicator_theme: "dark",
    indicator_border: true,
  };
  // 成功路径：补丁合并回配置状态并返回真，与真实 `updateConfig` 的回写行为一致。
  updateConfigMock.mockImplementation(
    async (patch: {
      show_recording_indicator?: boolean;
      show_quick_lexicon_notice?: boolean;
      show_directive_notice?: boolean;
      quick_lexicon_notice_duration_ms?: number;
      indicator_position?: IndicatorPosition;
      indicator_margin?: number;
      indicator_accent?: IndicatorAccent;
      indicator_opacity?: number;
      indicator_shape?: IndicatorShape;
      indicator_theme?: IndicatorTheme;
      indicator_border?: boolean;
    }) => {
      configStateMock.value = { ...configStateMock.value, ...patch };
      return true;
    },
  );
});

describe("浮窗设置分组", () => {
  /** 在下拉中按值点选：jsdom 无布局，选项始终不可见，只能按 `data-value` 定位。 */
  async function chooseOption(
    user: ReturnType<typeof userEvent.setup>,
    triggerName: string,
    value: string,
  ): Promise<void> {
    await user.click(screen.getByRole("combobox", { name: triggerName }));
    await waitFor(() => {
      expect(document.querySelector(`[data-value="${value}"]`)).not.toBeNull();
    });
    await user.click(document.querySelector(`[data-value="${value}"]`) as HTMLElement);
  }

  it("三个开关相互独立，提醒时长与样式项按规则显示", () => {
    render(Component);

    expect(screen.getByText("Indicator settings")).not.toBeNull();
    for (const name of ["Recording overlay", "Collection notice", "Directive notice"]) {
      expect((screen.getByRole("switch", { name }) as HTMLButtonElement).disabled).toBe(false);
    }
    expect(screen.getByRole("slider", { name: "Notice duration" })).not.toBeNull();
    expect(screen.getByText("2 s")).not.toBeNull();
    expect(screen.getByRole("combobox", { name: "Indicator position" })).not.toBeNull();
    expect(screen.getByRole("slider", { name: "Indicator spacing" })).not.toBeNull();
    expect(screen.getByText("64 px")).not.toBeNull();
    expect(screen.getByRole("combobox", { name: "Accent color" })).not.toBeNull();
    expect(screen.getByRole("slider", { name: "Opacity" })).not.toBeNull();
    expect(screen.getByText("75%")).not.toBeNull();
    expect(screen.getByRole("combobox", { name: "Corner shape" })).not.toBeNull();
    expect(screen.getByRole("combobox", { name: "Indicator theme" })).not.toBeNull();
    expect(screen.getByRole("switch", { name: "Indicator border" })).not.toBeNull();

    cleanup();
    configStateMock.value.show_recording_indicator = false;
    configStateMock.value.show_quick_lexicon_notice = true;
    configStateMock.value.show_directive_notice = false;
    render(Component);
    expect(screen.getByRole("slider", { name: "Notice duration" })).not.toBeNull();
    expect(screen.getByRole("combobox", { name: "Indicator position" })).not.toBeNull();

    cleanup();
    configStateMock.value.show_recording_indicator = false;
    configStateMock.value.show_quick_lexicon_notice = false;
    configStateMock.value.show_directive_notice = true;
    render(Component);
    expect(screen.getByRole("slider", { name: "Notice duration" })).not.toBeNull();
    expect(screen.getByRole("combobox", { name: "Indicator position" })).not.toBeNull();

    cleanup();
    configStateMock.value.show_recording_indicator = true;
    configStateMock.value.show_quick_lexicon_notice = false;
    configStateMock.value.show_directive_notice = false;
    render(Component);
    expect(screen.queryByRole("slider", { name: "Notice duration" })).toBeNull();
    expect(screen.getByRole("combobox", { name: "Indicator position" })).not.toBeNull();

    cleanup();
    configStateMock.value.show_recording_indicator = false;
    configStateMock.value.show_quick_lexicon_notice = false;
    configStateMock.value.show_directive_notice = false;
    render(Component);
    for (const name of ["Recording overlay", "Collection notice", "Directive notice"]) {
      expect((screen.getByRole("switch", { name }) as HTMLButtonElement).disabled).toBe(false);
    }
    expect(screen.queryByRole("slider", { name: "Notice duration" })).toBeNull();
    expect(screen.queryByRole("combobox", { name: "Indicator position" })).toBeNull();
    expect(screen.queryByRole("slider", { name: "Indicator spacing" })).toBeNull();
    expect(screen.queryByRole("combobox", { name: "Accent color" })).toBeNull();
    expect(screen.queryByRole("slider", { name: "Opacity" })).toBeNull();
    expect(screen.queryByRole("combobox", { name: "Corner shape" })).toBeNull();
    expect(screen.queryByRole("combobox", { name: "Indicator theme" })).toBeNull();
    expect(screen.queryByRole("switch", { name: "Indicator border" })).toBeNull();
  });

  it("提醒时长滑块范围、步长与默认读数正确，松手落盘毫秒值", async () => {
    const user = userEvent.setup();
    render(Component);

    const slider = screen.getByRole("slider", { name: "Notice duration" });
    expect(slider.getAttribute("aria-valuemin")).toBe("1");
    expect(slider.getAttribute("aria-valuemax")).toBe("3");
    expect(slider.getAttribute("aria-valuenow")).toBe("2");
    expect(screen.getByText("2 s")).not.toBeNull();
    (slider as HTMLElement).focus();
    await user.keyboard("{ArrowRight}");

    await vi.waitFor(() => {
      expect(updateConfigMock).toHaveBeenCalledWith({ quick_lexicon_notice_duration_ms: 2500 });
    });
    await vi.waitFor(() => {
      expect(toastMocks.success).toHaveBeenCalledWith("Collection notice updated");
    });
  });

  it("关闭录音指示开关经命令落盘并提示成功", async () => {
    const user = userEvent.setup();
    render(Component);

    await user.click(screen.getByRole("switch", { name: "Recording overlay" }));

    expect(updateConfigMock).toHaveBeenCalledWith({ show_recording_indicator: false });
    await vi.waitFor(() => {
      expect(toastMocks.success).toHaveBeenCalledWith("Indicator settings updated");
    });
    expect(toastMocks.error).not.toHaveBeenCalled();
  });

  it("关闭收录提醒开关经命令落盘并提示成功", async () => {
    const user = userEvent.setup();
    render(Component);

    await user.click(screen.getByRole("switch", { name: "Collection notice" }));

    expect(updateConfigMock).toHaveBeenCalledWith({ show_quick_lexicon_notice: false });
    await vi.waitFor(() => {
      expect(toastMocks.success).toHaveBeenCalledWith("Collection notice updated");
    });
    expect(toastMocks.error).not.toHaveBeenCalled();
  });

  it("关闭指令提醒开关经命令落盘并提示成功", async () => {
    const user = userEvent.setup();
    render(Component);

    await user.click(screen.getByRole("switch", { name: "Directive notice" }));

    expect(updateConfigMock).toHaveBeenCalledWith({ show_directive_notice: false });
    await vi.waitFor(() => {
      expect(toastMocks.success).toHaveBeenCalledWith("Directive notice updated");
    });
    expect(toastMocks.error).not.toHaveBeenCalled();
  });

  it("浮窗位置渲染后端配置并切换落盘", async () => {
    configStateMock.value.indicator_position = "top";
    const user = userEvent.setup();
    render(Component);

    const trigger = screen.getByRole("combobox", { name: "Indicator position" });
    expect(trigger.textContent).toContain("Top center");
    await chooseOption(user, "Indicator position", "bottom");
    expect(updateConfigMock).toHaveBeenCalledWith({ indicator_position: "bottom" });
    await vi.waitFor(() => {
      expect(toastMocks.success).toHaveBeenCalledWith("Indicator settings updated");
    });
  });

  it("浮窗间距滑块松手经命令落盘并提示成功", async () => {
    const user = userEvent.setup();
    render(Component);

    const slider = screen.getByRole("slider", { name: "Indicator spacing" });
    expect(slider.getAttribute("aria-valuemin")).toBe("0");
    expect(slider.getAttribute("aria-valuemax")).toBe("256");
    expect(slider.getAttribute("aria-valuenow")).toBe("64");
    (slider as HTMLElement).focus();
    await user.keyboard("{ArrowRight}");

    await vi.waitFor(() => {
      expect(updateConfigMock).toHaveBeenCalledWith({ indicator_margin: 80 });
    });
    await vi.waitFor(() => {
      expect(toastMocks.success).toHaveBeenCalledWith("Indicator settings updated");
    });
  });

  it("浮窗配色渲染后端配置并切换落盘", async () => {
    configStateMock.value.indicator_accent = "emerald";
    const user = userEvent.setup();
    render(Component);

    const trigger = screen.getByRole("combobox", { name: "Accent color" });
    expect(trigger.textContent).toContain("Emerald");
    await chooseOption(user, "Accent color", "violet");
    expect(updateConfigMock).toHaveBeenCalledWith({ indicator_accent: "violet" });
    await vi.waitFor(() => {
      expect(toastMocks.success).toHaveBeenCalledWith("Indicator settings updated");
    });
  });

  it("不透明度滑块松手经命令落盘并提示成功", async () => {
    const user = userEvent.setup();
    render(Component);

    const slider = screen.getByRole("slider", { name: "Opacity" });
    expect(slider.getAttribute("aria-valuemin")).toBe("25");
    expect(slider.getAttribute("aria-valuemax")).toBe("100");
    expect(slider.getAttribute("aria-valuenow")).toBe("75");
    (slider as HTMLElement).focus();
    await user.keyboard("{ArrowRight}");

    await vi.waitFor(() => {
      expect(updateConfigMock).toHaveBeenCalledWith({ indicator_opacity: 80 });
    });
    await vi.waitFor(() => {
      expect(toastMocks.success).toHaveBeenCalledWith("Indicator settings updated");
    });
  });

  it("圆角形态渲染后端配置并切换落盘", async () => {
    configStateMock.value.indicator_shape = "rounded";
    const user = userEvent.setup();
    render(Component);

    const trigger = screen.getByRole("combobox", { name: "Corner shape" });
    expect(trigger.textContent).toContain("Rounded");
    await chooseOption(user, "Corner shape", "square");
    expect(updateConfigMock).toHaveBeenCalledWith({ indicator_shape: "square" });
    await vi.waitFor(() => {
      expect(toastMocks.success).toHaveBeenCalledWith("Indicator settings updated");
    });
  });

  it("浮窗主题渲染后端配置并切换落盘", async () => {
    configStateMock.value.indicator_theme = "light";
    const user = userEvent.setup();
    render(Component);

    const trigger = screen.getByRole("combobox", { name: "Indicator theme" });
    expect(trigger.textContent).toContain("Light");
    await chooseOption(user, "Indicator theme", "system");
    expect(updateConfigMock).toHaveBeenCalledWith({ indicator_theme: "system" });
    await vi.waitFor(() => {
      expect(toastMocks.success).toHaveBeenCalledWith("Indicator settings updated");
    });
  });

  it("浮窗主题选项按跟随系统、深色、浅色排序", async () => {
    const user = userEvent.setup();
    render(Component);

    await user.click(screen.getByRole("combobox", { name: "Indicator theme" }));
    await waitFor(() => {
      expect(document.querySelector('[data-value="system"]')).not.toBeNull();
    });
    const values = Array.from(document.querySelectorAll('[role="option"][data-value]')).map(
      (item) => item.getAttribute("data-value"),
    );
    expect(values).toEqual(["system", "dark", "light"]);
  });

  it("浮窗描边开关经命令落盘并提示成功", async () => {
    const user = userEvent.setup();
    render(Component);

    await user.click(screen.getByRole("switch", { name: "Indicator border" }));

    expect(updateConfigMock).toHaveBeenCalledWith({ indicator_border: false });
    await vi.waitFor(() => {
      expect(toastMocks.success).toHaveBeenCalledWith("Indicator settings updated");
    });
  });

  it("浮窗间距落盘失败时报错并回落到后端值", async () => {
    const user = userEvent.setup();
    render(Component);
    updateConfigMock.mockImplementationOnce(async () => false);

    const slider = screen.getByRole("slider", { name: "Indicator spacing" });
    (slider as HTMLElement).focus();
    await user.keyboard("{ArrowRight}");

    await vi.waitFor(() => {
      expect(toastMocks.error).toHaveBeenCalledWith("Failed to update indicator settings");
    });
    await vi.waitFor(() => {
      expect(
        screen.getByRole("slider", { name: "Indicator spacing" }).getAttribute("aria-valuenow"),
      ).toBe("64");
    });
  });
});
