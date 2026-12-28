import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { cleanup, render, screen } from "@testing-library/svelte";
import userEvent from "@testing-library/user-event";
import { tick } from "svelte";
import { configState, hydrateConfig } from "#libs/hooks/config.svelte";
import { reportCommandFailure } from "#libs/commands/cores";
import type { Config_Serialize } from "#libs/commands/types";
import { alignLocale } from "#libs/i18n/locale.svelte";
import { getLocale } from "#libs/i18n/paraglide/runtime";
import Harness from "../stubs/root-layout-harness.svelte";

// 主窗口布局回归：外观初始化只跑一次，未落盘的预览不得被重初始化覆盖。
// 背景：initAppearance 读写同一批外观状态，若被包进跟踪型 effect，
// 每次改动都会触发“从磁盘全量重读”，字重拖拽预览会被存量打回导致滑块冻住。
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
if (typeof window.matchMedia === "undefined") {
  Object.defineProperty(window, "matchMedia", {
    writable: true,
    value: (query: string) => ({
      matches: false,
      media: query,
      addEventListener: () => {},
      removeEventListener: () => {},
      addListener: () => {},
      removeListener: () => {},
      dispatchEvent: () => false,
    }),
  });
}

vi.mock("mode-watcher", async (importOriginal) => {
  const Empty = (await import("../stubs/empty.svelte")).default;
  return {
    ...(await importOriginal<typeof import("mode-watcher")>()),
    ModeWatcher: Empty,
    userPrefersMode: { current: "system" },
    setMode: vi.fn(),
  };
});

vi.mock("@tauri-apps/api/window", () => ({
  getCurrentWindow: () => ({ onCloseRequested: async () => async () => {} }),
}));

// 主窗口壳层真实渲染布局容器与兜底指示；本文件只测启动副作用，局部替身跳过依赖链
vi.mock("#components/layout/layout-container.svelte", async () => ({
  default: (await import("../stubs/layout-container-stub.svelte")).default,
}));

vi.mock("#components/layout/recording-indicator-fallback.svelte", async () => ({
  default: (await import("../stubs/empty.svelte")).default,
}));

vi.mock("#libs/hooks/config.svelte", () => ({
  configState: { value: null },
  configValue: (_key: string, fallback: unknown) => fallback,
  hydrateConfig: vi.fn(async () => {}),
}));

vi.mock("#libs/hooks/deep-link.svelte", () => ({
  initDeepLinks: vi.fn(async () => async () => {}),
}));

vi.mock("#libs/hooks/service.svelte", () => ({
  listenShortcutVoice: vi.fn(async () => {}),
  listenQuickLexicon: vi.fn(async () => {}),
  listenDirective: vi.fn(async () => {}),
  listenTrayStateChanged: vi.fn(async () => {}),
}));

vi.mock("#libs/hooks/updater.svelte", () => ({
  maybeAutoCheckForUpdate: vi.fn(),
}));

vi.mock("#libs/commands", () => ({
  default: { quitApp: () => ({ failed: () => {} }) },
}));

vi.mock("#libs/commands/cores", () => ({
  reportCommandFailure: vi.fn(),
}));

vi.mock("#libs/i18n/locale.svelte", () => ({
  alignLocale: vi.fn(),
}));

vi.mock("#libs/i18n/paraglide/runtime", () => ({
  getLocale: vi.fn(),
}));

/** 等挂载期后台水合走完：$effect → hydrateConfig → 对齐语言，全是跨微任务的异步链 */
async function flushHydrate(): Promise<void> {
  for (let i = 0; i < 5; i += 1) {
    await tick();
    await new Promise((resolve) => setTimeout(resolve, 0));
  }
}

afterEach(() => {
  cleanup();
  document.body.removeAttribute("style");
});

beforeEach(() => {
  vi.clearAllMocks();
  localStorage.clear();
  configState.value = null;
  vi.mocked(hydrateConfig).mockResolvedValue(undefined);
  vi.mocked(getLocale).mockReturnValue("en");
});

describe("主窗口布局外观对齐", () => {
  it("首帧按存量对齐字重", async () => {
    localStorage.setItem("font-weight", "700");
    render(Harness);

    expect(screen.getByTestId("weight").textContent).toBe("700");
    expect(document.documentElement.style.getPropertyValue("--app-font-weight")).toBe("700");
  });

  it("未落盘的字重预览不被重初始化覆盖", async () => {
    const user = userEvent.setup();
    render(Harness);
    expect(screen.getByTestId("weight").textContent).toBe("400");

    await user.click(screen.getByRole("button", { name: "preview-500" }));
    expect(screen.getByTestId("weight").textContent).toBe("500");
    expect(document.documentElement.style.getPropertyValue("--app-font-weight")).toBe("500");
    // 预览语义：内存与样式即时生效，磁盘保持不动
    expect(localStorage.getItem("font-weight")).toBeNull();
    // 等 effect 全部 flush：若初始化被重复订阅，此处会被存量打回 400
    await new Promise((resolve) => setTimeout(resolve, 50));
    expect(screen.getByTestId("weight").textContent).toBe("500");
    expect(document.documentElement.style.getPropertyValue("--app-font-weight")).toBe("500");
  });
});

describe("主窗口布局启动水合", () => {
  const saved: Config_Serialize = {
    locale: "zh-CN",
    auto_start: true,
    remember_window: true,
    auto_check_update: true,
    tray_enabled: true,
    show_recording_indicator: true,
    indicator_position: "bottom",
    indicator_margin: 64,
    indicator_accent: "signal_red",
    indicator_opacity: 75,
    indicator_shape: "pill",
    indicator_theme: "dark",
    indicator_border: true,
    close_behavior: "prompt",
    shortcut_quick_open: "",
    shortcut_output: "clipboard",
    shortcut_paste_restore: false,
    shortcut_paste_shortcut: "ctrl_v",
    custom_model_dirs: {},
    active_lexicon_groups: [],
    strip_trailing_punct: "",
    number_conversion: "off",
    pinyin_correction_enabled: false,
    pinyin_correction_rules: [],
    pinyin_correction_apply_recognition: true,
    pinyin_correction_apply_directive: true,
    shortcut_voice: "",
    shortcut_quick_lexicon: "",
    shortcut_directive: "",
    quick_lexicon_group: "global",
    show_quick_lexicon_notice: true,
    quick_lexicon_notice_duration_ms: 2000,
    show_directive_notice: true,
    asr_language: "chinese",
    service_mode: "internal",
    service_selected_model: "",
    service_selected_device: "",
    service_server_path: "",
    service_port: 6006,
    service_threads: 0,
    service_provider: "cpu",
    schema_version: 1,
  };

  it("水合成功且语言不一致时对齐且不重载", async () => {
    configState.value = saved;
    render(Harness);
    await flushHydrate();

    expect(hydrateConfig).toHaveBeenCalledOnce();
    expect(alignLocale).toHaveBeenCalledWith("zh-CN");
  });

  it("语言已一致时不调用对齐", async () => {
    configState.value = { ...saved, locale: "en" };
    render(Harness);
    await flushHydrate();

    expect(hydrateConfig).toHaveBeenCalledOnce();
    expect(alignLocale).not.toHaveBeenCalled();
  });

  it("水合构造期抛错时上报且不阻断首帧", async () => {
    vi.mocked(hydrateConfig).mockRejectedValueOnce(new Error("boom"));
    render(Harness);
    await flushHydrate();

    expect(reportCommandFailure).toHaveBeenCalledWith("[config] hydrate threw", expect.anything());
    expect(alignLocale).not.toHaveBeenCalled();
    // 首帧照常渲染，不白屏（getBy* 找不到会直接抛错，本身即断言）
    expect(screen.getByTestId("weight").textContent).not.toBeNull();
  });
});
