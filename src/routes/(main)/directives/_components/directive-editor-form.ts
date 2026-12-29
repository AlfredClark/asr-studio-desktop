// 指令编辑器纯表单逻辑：步骤组件与父组件共享的类型与数值解析。

import {
  DIRECTIVE_INTERVAL_MAX,
  DIRECTIVE_INTERVAL_MIN,
  DIRECTIVE_TOLERANCE_MAX,
} from "#libs/hooks/directives.svelte";

/** 操作类型：按键序列或插入文本；切换时保留两边草稿 */
export type OperationKind = "keys" | "text";

/** 内联校验错误：下一步 / 保存时设置，编辑对应字段即清除 */
export interface DirectiveEditorErrors {
  name?: string;
  trigger?: string;
  balance?: string;
  text?: string;
}

/** 解析落盘用间隔：非法钳到后端同口径 */
export function parseIntervalMs(raw: string): number {
  const parsed = Number.parseInt(raw, 10);
  if (Number.isNaN(parsed)) return DIRECTIVE_INTERVAL_MIN;
  return Math.min(DIRECTIVE_INTERVAL_MAX, Math.max(DIRECTIVE_INTERVAL_MIN, parsed));
}

/** 解析落盘用容错：开关关即 0，非法钳到 1..上限 */
export function parseTolerance(fuzzy: boolean, raw: string): number {
  if (!fuzzy) return 0;
  const parsed = Number.parseInt(raw, 10);
  if (Number.isNaN(parsed)) return 1;
  return Math.min(DIRECTIVE_TOLERANCE_MAX, Math.max(1, parsed));
}
