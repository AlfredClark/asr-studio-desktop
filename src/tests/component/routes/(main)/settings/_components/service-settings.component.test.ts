import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { cleanup, render, screen, waitFor } from "@testing-library/svelte";
import userEvent from "@testing-library/user-event";
import type {
  IndicatorAccent,
  IndicatorPosition,
  IndicatorShape,
  IndicatorTheme,
  ServiceMode,
  ServiceProvider,
} from "#libs/commands/types";
import Component from "../../../../../../routes/(main)/settings/_components/service-settings.svelte";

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

// 纯替身：分组依赖的外部状态（后端配置、提示、文件选择器）全部 mock，
// 只验证分组的接线逻辑——选项渲染、显隐、切换调用与成功/失败分支。
const updateConfigMock = vi.hoisted(() => vi.fn());
const toastMocks = vi.hoisted(() => ({
  success: vi.fn(),
  error: vi.fn(),
}));
const openDialogMock = vi.hoisted(() => vi.fn());
const configStateMock = vi.hoisted(() => ({
  value: {
    service_mode: "internal",
    service_server_path: "",
    service_port: 6006,
    service_threads: 0,
    service_provider: "cpu",
    show_recording_indicator: true,
    indicator_position: "bottom",
    indicator_margin: 56,
    indicator_accent: "signal_red",
    indicator_opacity: 94,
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

vi.mock("@tauri-apps/plugin-dialog", () => ({
  open: openDialogMock,
}));

afterEach(() => {
  cleanup();
  // bits-ui 下拉打开时给 body 加滚动锁定样式，jsdom 内卸载后不会自动还原，
  // 这里手动清理，避免泄漏到后续用例导致点击被 pointer-events 拦截。
  document.body.removeAttribute("style");
});

beforeEach(() => {
  vi.clearAllMocks();
  configStateMock.value = {
    service_mode: "internal",
    service_server_path: "",
    service_port: 6006,
    service_threads: 0,
    service_provider: "cpu",
    show_recording_indicator: true,
    indicator_position: "bottom",
    indicator_margin: 56,
    indicator_accent: "signal_red",
    indicator_opacity: 94,
    indicator_shape: "pill",
    indicator_theme: "dark",
    indicator_border: true,
  };
  // 成功路径：补丁合并回配置状态并返回真，与真实 `updateConfig` 的回写行为一致。
  updateConfigMock.mockImplementation(
    async (patch: {
      service_mode?: ServiceMode;
      service_server_path?: string;
      service_port?: number;
      service_threads?: number;
      service_provider?: ServiceProvider;
      show_recording_indicator?: boolean;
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

describe("服务设置分组", () => {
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

  it("内部模式只渲染模式选择，其余四项隐藏", () => {
    render(Component);

    expect(screen.getByText("Service")).not.toBeNull();
    expect(screen.getByRole("combobox", { name: "Service mode" })).not.toBeNull();
    expect(screen.queryByText("Server binary path")).toBeNull();
    expect(screen.queryByText("Port")).toBeNull();
    expect(screen.queryByText("Worker threads")).toBeNull();
    expect(screen.queryByText("Inference backend")).toBeNull();
  });

  it("本机模式展示四项外部设置", () => {
    configStateMock.value.service_mode = "external";
    render(Component);

    expect(screen.getByText("Server binary path")).not.toBeNull();
    expect(screen.getByText("Port")).not.toBeNull();
    expect(screen.getByText("Worker threads")).not.toBeNull();
    expect(screen.getByText("Inference backend")).not.toBeNull();
  });

  it("切换服务模式落盘并提示成功", async () => {
    const user = userEvent.setup();
    render(Component);

    await chooseOption(user, "Service mode", "external");

    expect(updateConfigMock).toHaveBeenCalledWith({ service_mode: "external" });
    expect(toastMocks.success).toHaveBeenCalledWith("Service settings updated");
  });

  it("切换失败提示失败", async () => {
    updateConfigMock.mockResolvedValue(false);
    const user = userEvent.setup();
    render(Component);

    await chooseOption(user, "Service mode", "external");

    expect(toastMocks.error).toHaveBeenCalledWith("Failed to update service settings");
  });

  it("端口非法输入提示且不落盘", async () => {
    configStateMock.value.service_mode = "external";
    const user = userEvent.setup();
    render(Component);

    const portInput = screen.getByLabelText("Port");
    await user.clear(portInput);
    await user.type(portInput, "99999");
    await user.tab();

    expect(toastMocks.error).toHaveBeenCalledWith("Port must be between 1 and 65535");
    expect(updateConfigMock).not.toHaveBeenCalled();
  });

  it("端口合法输入失焦落盘", async () => {
    configStateMock.value.service_mode = "external";
    const user = userEvent.setup();
    render(Component);

    const portInput = screen.getByLabelText("Port");
    await user.clear(portInput);
    await user.type(portInput, "7006");
    await user.tab();

    await waitFor(() => {
      expect(updateConfigMock).toHaveBeenCalledWith({ service_port: 7006 });
    });
    expect(toastMocks.success).toHaveBeenCalledWith("Service settings updated");
  });

  it("线程数非法输入提示且不落盘", async () => {
    configStateMock.value.service_mode = "external";
    const user = userEvent.setup();
    render(Component);

    const threadsInput = screen.getByLabelText("Worker threads");
    await user.clear(threadsInput);
    await user.type(threadsInput, "-1");
    await user.tab();

    expect(toastMocks.error).toHaveBeenCalledWith("Threads must be a non-negative integer");
    expect(updateConfigMock).not.toHaveBeenCalled();
  });

  it("浏览按钮经文件选择器落盘路径", async () => {
    configStateMock.value.service_mode = "external";
    openDialogMock.mockResolvedValue("/opt/sherpa-onnx/bin/server");
    const user = userEvent.setup();
    render(Component);

    await user.click(screen.getByRole("button", { name: "Browse…" }));

    await waitFor(() => {
      expect(openDialogMock).toHaveBeenCalledWith({ directory: false, multiple: false });
      expect(updateConfigMock).toHaveBeenCalledWith({
        service_server_path: "/opt/sherpa-onnx/bin/server",
      });
    });
  });

  it("取消文件选择静默返回", async () => {
    configStateMock.value.service_mode = "external";
    openDialogMock.mockResolvedValue(null);
    const user = userEvent.setup();
    render(Component);

    await user.click(screen.getByRole("button", { name: "Browse…" }));

    await waitFor(() => {
      expect(openDialogMock).toHaveBeenCalled();
    });
    expect(updateConfigMock).not.toHaveBeenCalled();
  });

  it("切换推理后端落盘", async () => {
    configStateMock.value.service_mode = "external";
    const user = userEvent.setup();
    render(Component);

    await chooseOption(user, "Inference backend", "cuda");

    expect(updateConfigMock).toHaveBeenCalledWith({ service_provider: "cuda" });
    expect(toastMocks.success).toHaveBeenCalledWith("Service settings updated");
  });

  it("录音指示开关与二级项渲染，关闭时隐藏位置与间距", () => {
    render(Component);

    expect(screen.getByRole("switch", { name: "Recording indicator" })).not.toBeNull();
    expect(screen.getByRole("combobox", { name: "Indicator position" })).not.toBeNull();
    expect(screen.getByRole("slider", { name: "Indicator spacing" })).not.toBeNull();
    expect(screen.getByText("56 px")).not.toBeNull();
    expect(screen.getByRole("combobox", { name: "Accent color" })).not.toBeNull();
    expect(screen.getByRole("slider", { name: "Opacity" })).not.toBeNull();
    expect(screen.getByText("94%")).not.toBeNull();
    expect(screen.getByRole("combobox", { name: "Corner shape" })).not.toBeNull();
    expect(screen.getByRole("combobox", { name: "Indicator theme" })).not.toBeNull();
    expect(screen.getByRole("switch", { name: "Indicator border" })).not.toBeNull();

    cleanup();
    configStateMock.value.show_recording_indicator = false;
    render(Component);
    expect(screen.queryByRole("combobox", { name: "Indicator position" })).toBeNull();
    expect(screen.queryByRole("slider", { name: "Indicator spacing" })).toBeNull();
    expect(screen.queryByRole("combobox", { name: "Accent color" })).toBeNull();
    expect(screen.queryByRole("slider", { name: "Opacity" })).toBeNull();
    expect(screen.queryByRole("combobox", { name: "Corner shape" })).toBeNull();
    expect(screen.queryByRole("combobox", { name: "Indicator theme" })).toBeNull();
    expect(screen.queryByRole("switch", { name: "Indicator border" })).toBeNull();
  });

  it("关闭录音指示开关经命令落盘并提示成功", async () => {
    const user = userEvent.setup();
    render(Component);

    await user.click(screen.getByRole("switch", { name: "Recording indicator" }));

    expect(updateConfigMock).toHaveBeenCalledWith({ show_recording_indicator: false });
    await vi.waitFor(() => {
      expect(toastMocks.success).toHaveBeenCalledWith("Service settings updated");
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
      expect(toastMocks.success).toHaveBeenCalledWith("Service settings updated");
    });
  });

  it("浮窗间距滑块松手经命令落盘并提示成功", async () => {
    const user = userEvent.setup();
    render(Component);

    const slider = screen.getByRole("slider", { name: "Indicator spacing" });
    expect(slider.getAttribute("aria-valuenow")).toBe("56");
    (slider as HTMLElement).focus();
    await user.keyboard("{ArrowRight}");

    await vi.waitFor(() => {
      expect(updateConfigMock).toHaveBeenCalledWith({ indicator_margin: 60 });
    });
    await vi.waitFor(() => {
      expect(toastMocks.success).toHaveBeenCalledWith("Service settings updated");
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
      expect(toastMocks.success).toHaveBeenCalledWith("Service settings updated");
    });
  });

  it("不透明度滑块松手经命令落盘并提示成功", async () => {
    const user = userEvent.setup();
    render(Component);

    const slider = screen.getByRole("slider", { name: "Opacity" });
    expect(slider.getAttribute("aria-valuenow")).toBe("94");
    (slider as HTMLElement).focus();
    await user.keyboard("{ArrowRight}");

    await vi.waitFor(() => {
      expect(updateConfigMock).toHaveBeenCalledWith({ indicator_opacity: 95 });
    });
    await vi.waitFor(() => {
      expect(toastMocks.success).toHaveBeenCalledWith("Service settings updated");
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
      expect(toastMocks.success).toHaveBeenCalledWith("Service settings updated");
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
      expect(toastMocks.success).toHaveBeenCalledWith("Service settings updated");
    });
  });

  it("浮窗描边开关经命令落盘并提示成功", async () => {
    const user = userEvent.setup();
    render(Component);

    await user.click(screen.getByRole("switch", { name: "Indicator border" }));

    expect(updateConfigMock).toHaveBeenCalledWith({ indicator_border: false });
    await vi.waitFor(() => {
      expect(toastMocks.success).toHaveBeenCalledWith("Service settings updated");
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
      expect(toastMocks.error).toHaveBeenCalledWith("Failed to update service settings");
    });
    await vi.waitFor(() => {
      expect(
        screen.getByRole("slider", { name: "Indicator spacing" }).getAttribute("aria-valuenow"),
      ).toBe("56");
    });
  });
});
