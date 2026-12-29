// 浮窗设置分组的常量、候选项与展示格式化；值域与后端 `cores/config.rs` 保持同步。

import type {
  IndicatorAccent,
  IndicatorPosition,
  IndicatorShape,
  IndicatorTheme,
} from "#libs/commands/types";
import { m } from "#libs/i18n/paraglide/messages";

/** 悬浮指示间距范围与步进：与后端 `cores/config.rs` 的 `INDICATOR_MARGIN_*` 保持同步 */
export const INDICATOR_MARGIN_MIN = 0;
export const INDICATOR_MARGIN_MAX = 256;
export const INDICATOR_MARGIN_STEP = 16;
export const INDICATOR_MARGIN_DEFAULT = 64;

/** 悬浮指示背景不透明度范围与默认值：与后端 `cores/config.rs` 的 `INDICATOR_OPACITY_*` 保持同步 */
export const INDICATOR_OPACITY_MIN = 25;
export const INDICATOR_OPACITY_MAX = 100;
export const INDICATOR_OPACITY_STEP = 5;
export const INDICATOR_OPACITY_DEFAULT = 75;

/** 收录提醒时长范围、步长与默认值：与后端 `cores/config.rs` 的 `QUICK_LEXICON_NOTICE_MS_*` 保持同步 */
export const NOTICE_DURATION_MIN_S = 1;
export const NOTICE_DURATION_MAX_S = 3;
export const NOTICE_DURATION_STEP_S = 0.5;
export const NOTICE_DURATION_DEFAULT_MS = 2000;

/** 浮窗位置候选项：值与后端 `IndicatorPosition` 落盘标签一一对应 */
export const positionItems: { value: IndicatorPosition; label: string }[] = [
  { value: "top", label: m.settings_indicator_position_option_top() },
  { value: "bottom", label: m.settings_indicator_position_option_bottom() },
];

/** 浮窗配色候选项：值与后端 `IndicatorAccent` 落盘标签一一对应 */
export const accentItems: { value: IndicatorAccent; label: string }[] = [
  { value: "signal_red", label: m.settings_indicator_accent_option_signal_red() },
  { value: "amber", label: m.settings_indicator_accent_option_amber() },
  { value: "sky", label: m.settings_indicator_accent_option_sky() },
  { value: "emerald", label: m.settings_indicator_accent_option_emerald() },
  { value: "violet", label: m.settings_indicator_accent_option_violet() },
];

/** 圆角形态候选项：值与后端 `IndicatorShape` 落盘标签一一对应 */
export const shapeItems: { value: IndicatorShape; label: string }[] = [
  { value: "pill", label: m.settings_indicator_shape_option_pill() },
  { value: "rounded", label: m.settings_indicator_shape_option_rounded() },
  { value: "square", label: m.settings_indicator_shape_option_square() },
];

/** 浮窗主题候选项：值与后端 `IndicatorTheme` 落盘标签一一对应 */
export const themeItems: { value: IndicatorTheme; label: string }[] = [
  { value: "system", label: m.settings_indicator_theme_option_system() },
  { value: "dark", label: m.settings_indicator_theme_option_dark() },
  { value: "light", label: m.settings_indicator_theme_option_light() },
];

/** 提醒时长读数：整数秒不带小数，半秒档保留一位 */
export function formatNoticeDuration(seconds: number): string {
  return Number.isInteger(seconds) ? `${seconds} s` : `${seconds.toFixed(1)} s`;
}
