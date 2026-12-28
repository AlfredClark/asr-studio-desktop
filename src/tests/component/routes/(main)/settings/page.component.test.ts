import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { cleanup, render, screen } from "@testing-library/svelte";
import userEvent from "@testing-library/user-event";
import type { Config_Serialize } from "#libs/commands/types";
import Page from "../../../../../routes/(main)/settings/+page.svelte";

// bits-ui 组件在 jsdom 下缺失的浏览器 API，就地补齐（同通用设置分组测试）。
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

// 纯替身：五个设置分组依赖的外部状态（后端配置、运行时语言、外观、主题、系统字体、提示）全部 mock，
// 只验证设置页的组装——标题、五分组顺序、重置入口与开关接线。
const updateConfigMock = vi.hoisted(() => vi.fn());
const resetConfigMock = vi.hoisted(() => vi.fn());
const setLocaleMock = vi.hoisted(() => vi.fn());
const setModeMock = vi.hoisted(() => vi.fn());
const resetAppearanceMock = vi.hoisted(() => vi.fn());
const setLayoutNameMock = vi.hoisted(() => vi.fn());
const setColorThemeMock = vi.hoisted(() => vi.fn());
const setFontFamilyMock = vi.hoisted(() => vi.fn());
const setFontWeightMock = vi.hoisted(() => vi.fn());
const setFontSizeMock = vi.hoisted(() => vi.fn());
const getSystemFontsMock = vi.hoisted(() => vi.fn());
const layoutStateMock = vi.hoisted(() => ({ name: "tabs" }));
const colorThemeStateMock = vi.hoisted(() => ({ name: "neutral" }));
const fontStateMock = vi.hoisted(() => ({ family: "system", weight: 400, size: 100 }));
const toastMocks = vi.hoisted(() => ({
  loading: vi.fn(() => 1),
  dismiss: vi.fn(),
  success: vi.fn(),
  error: vi.fn(),
}));

const defaults: Config_Serialize = {
  locale: "en",
  auto_start: false,
  remember_window: false,
  auto_check_update: false,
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

const configStateMock = vi.hoisted((): { value: Config_Serialize | null } => ({ value: null }));
const configValueMock = vi.hoisted(() => (key: string, fallback: unknown) => {
  const state = configStateMock.value as unknown as Record<string, unknown> | null;
  return state?.[key] ?? fallback;
});

vi.mock("#libs/hooks/config.svelte", () => ({
  configState: configStateMock,
  configValue: configValueMock,
  updateConfig: updateConfigMock,
  resetConfig: resetConfigMock,
}));

vi.mock("#libs/i18n/paraglide/runtime", async (importOriginal) => {
  const actual = await importOriginal<typeof import("#libs/i18n/paraglide/runtime")>();
  return {
    ...actual,
    getLocale: () => configStateMock.value?.locale ?? "en",
    setLocale: setLocaleMock,
  };
});

vi.mock("mode-watcher", () => ({
  userPrefersMode: { current: "system" },
  setMode: setModeMock,
}));

vi.mock("#libs/hooks/appearance.svelte", () => ({
  layoutState: layoutStateMock,
  setLayoutName: setLayoutNameMock,
  colorThemeState: colorThemeStateMock,
  setColorTheme: setColorThemeMock,
  DEFAULT_FONT_FAMILY: "system",
  MIN_FONT_WEIGHT: 100,
  MAX_FONT_WEIGHT: 900,
  FONT_WEIGHT_STEP: 100,
  FONT_SIZE_OPTIONS: [75, 80, 85, 90, 95, 100, 105, 110, 115, 120, 125],
  fontState: fontStateMock,
  buildFontStack: (family: string) =>
    family === "system" ? "default-stack" : `"${family}", default-stack`,
  sanitizeFontFamily: (value: string) => value.trim(),
  setFontFamily: setFontFamilyMock,
  setFontWeight: setFontWeightMock,
  setFontSize: setFontSizeMock,
  resetAppearance: resetAppearanceMock,
}));

vi.mock("tauri-plugin-system-fonts-api", () => ({
  getSystemFonts: getSystemFontsMock,
}));

vi.mock("#libs/utils/toast", () => ({ toast: toastMocks }));

beforeEach(() => {
  vi.clearAllMocks();
  configStateMock.value = { ...defaults };
  layoutStateMock.name = "tabs";
  colorThemeStateMock.name = "neutral";
  fontStateMock.family = "system";
  fontStateMock.weight = 400;
  fontStateMock.size = 100;
  getSystemFontsMock.mockResolvedValue([]);
  updateConfigMock.mockResolvedValue(true);
  resetConfigMock.mockResolvedValue({ ...defaults });
});

afterEach(() => {
  cleanup();
  document.body.removeAttribute("style");
});

describe("设置页", () => {
  it("渲染页标题、五分组顺序及重置入口", () => {
    const { container } = render(Page);

    expect(screen.getByText("Settings")).not.toBeNull();
    const titles = Array.from(container.querySelectorAll('[data-slot="card-title"]')).map((title) =>
      title.textContent?.trim(),
    );
    expect(titles.slice(0, 5)).toEqual([
      "General",
      "Appearance",
      "Indicator settings",
      "Service",
      "Shortcuts",
    ]);
    expect(screen.getByText("Language")).not.toBeNull();
    expect(screen.getByRole("button", { name: "Reset to defaults" })).not.toBeNull();
  });

  it("开关渲染后端配置的当前态", () => {
    render(Page);

    expect(screen.getByRole("switch", { name: "Autostart" }).getAttribute("data-state")).toBe(
      "unchecked",
    );
    expect(screen.getByRole("switch", { name: "System tray" }).getAttribute("data-state")).toBe(
      "checked",
    );
  });

  it("打开自启开关经命令落盘，成功后提示", async () => {
    const user = userEvent.setup();
    render(Page);

    await user.click(screen.getByRole("switch", { name: "Autostart" }));

    expect(updateConfigMock).toHaveBeenCalledWith({ auto_start: true });
    await vi.waitFor(() => {
      expect(toastMocks.success).toHaveBeenCalled();
    });
    expect(setLocaleMock).not.toHaveBeenCalled();
  });

  it("语言下拉展示当前语言", () => {
    render(Page);

    const trigger = screen.getByRole("combobox", { name: "Language" });
    expect(trigger.textContent).toContain("English");
  });
});
