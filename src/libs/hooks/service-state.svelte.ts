// 识别服务跨页面共享的响应式状态与基础展示 helper。
import type { AudioDevice, ModelEntry } from "#libs/commands/types";
import { m } from "#libs/i18n/paraglide/messages";
import type { RecognitionRecord, ServiceSnapshot, TestResult } from "#libs/hooks/service-history";

/** 跨页面共享的服务状态；选择项只放会话内存，不落盘 */
export const serviceState = $state<{
  /** 后端状态快照 */
  status: ServiceSnapshot | null;
  /** 可选模型（仅就绪） */
  models: ModelEntry[];
  /** 录音设备 */
  devices: AudioDevice[];
  /** 当前选中的模型 id */
  selectedModel: string | null;
  /** 当前选中的设备 id */
  selectedDevice: string | null;
  /** 录制中 */
  recording: boolean;
  /** 识别中（转写命令结算前） */
  recognizing: boolean;
  /** 模型切换中（停旧启新串行段） */
  switching: boolean;
  /** 最近一次识别结果 */
  result: TestResult | null;
  /** 会话级识别历史：最新在前，只放会话内存，重启即失效 */
  history: RecognitionRecord[];
}>({
  status: null,
  models: [],
  devices: [],
  selectedModel: null,
  selectedDevice: null,
  recording: false,
  recognizing: false,
  switching: false,
  result: null,
  history: [],
});

/** “系统默认”输入选项 id：与后端 `features::audio::DEFAULT_DEVICE_ID` 同字面量， 改名需两端同步 */
export const DEFAULT_DEVICE_ID = "default";

/** 设备下拉展示名：合成项走本地化文案，否则用系统上报的原名 */
export function deviceLabel(device: AudioDevice): string {
  return device.id === DEFAULT_DEVICE_ID ? m.service_device_system_default() : device.name;
}
