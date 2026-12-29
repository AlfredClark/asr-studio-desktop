// 指令的前端内存态：数组顺序即展示顺序；写操作经命令落盘后刷新。
// 触发文本的拼音口径复用词库（`suggestLexiconPinyin` + 归一），触发匹配下期同样走词库口径。
import { SvelteSet } from "svelte/reactivity";
import commands from "#libs/commands";
import { reportCommandFailure } from "#libs/commands/cores";
import type { Directive, DirectiveAction } from "#libs/commands/types";
import { normalizeLexiconPinyin, suggestLexiconPinyin } from "#libs/hooks/lexicon.svelte";
import {
  correctionSetForDirective,
  foldPinyinText,
  type PinyinCorrectionSetting,
} from "#libs/pinyin-correction";
import { m } from "#libs/i18n/paraglide/messages";
import { toast } from "#libs/utils/toast";
import { formatExportTimestamp } from "#libs/utils/format";

/** 触发间隔上下界：毫秒，与后端 `INTERVAL_MS_*` 同口径，输入时钳制 */
export const DIRECTIVE_INTERVAL_MIN = 0;
/** 触发间隔上下界：毫秒，与后端 `INTERVAL_MS_*` 同口径，输入时钳制 */
export const DIRECTIVE_INTERVAL_MAX = 5000;
/** 拼音容错上下界：允许的最大音节编辑距离，与后端 `TOLERANCE_*` 同口径；0 为关闭 */
export const DIRECTIVE_TOLERANCE_MIN = 0;
/** 拼音容错上下界：允许的最大音节编辑距离，与后端 `TOLERANCE_*` 同口径；0 为关闭 */
export const DIRECTIVE_TOLERANCE_MAX = 2;

/** 跨页面共享的指令状态；首帧水合前为空表 */
export const directiveState = $state<{ value: Directive[] }>({ value: [] });

/** 拉取指令表；失败上报并返回假，调用方按此分支 */
export async function refreshDirectives(): Promise<boolean> {
  const result = await commands.listDirectives().result();
  if (result.status === "error") {
    reportCommandFailure("[directives] failed to load directives", result.error);
    return false;
  }
  directiveState.value = result.data;
  return true;
}

/** 同步快照并提示成功；`notify=false` 用于高频排序操作，避免连续 toast */
async function settle(
  result: { status: "ok"; data: unknown } | { status: "error"; error: unknown },
  scope: string,
  notify = true,
  successMessage: string = m.directives_updated(),
): Promise<boolean> {
  if (result.status === "error") {
    toast.error(m.directives_update_failed());
    reportCommandFailure(`[directives] ${scope} failed`, result.error);
    return false;
  }
  if (notify) toast.success(successMessage);
  await refreshDirectives();
  return true;
}

/** 新建指令输入：拼音缺省时后端按触发文本自动建议 */
export interface NewDirective {
  /** 展示名 */
  name: string;
  /** 触发文本 */
  triggerText: string;
  /** 触发拼音（空格分隔），缺省自动建议 */
  triggerPinyin?: string;
  /** 是否启用 */
  enabled: boolean;
  /** 事件间隔毫秒 */
  intervalMs: number;
  /** 拼音容错：允许的最大音节编辑距离；0 为关闭 */
  tolerance: number;
  /** 按键事件序列 */
  actions: DirectiveAction[];
  /** 插入文本；提供即文本模式，缺省为按键模式 */
  insertText?: string;
}

/** 新建指令 */
export async function createDirective(input: NewDirective): Promise<boolean> {
  return settle(
    await commands
      .createDirective(
        input.name,
        input.triggerText,
        input.triggerPinyin ?? null,
        input.enabled,
        input.intervalMs,
        input.tolerance,
        input.actions,
        input.insertText ?? null,
      )
      .result(),
    "create directive",
    true,
    m.directives_create_done(),
  );
}

/** 更新指令输入：各字段缺省即不改，动作序列整包替换 */
export interface DirectivePatch {
  /** 展示名 */
  name?: string;
  /** 触发文本 */
  triggerText?: string;
  /** 触发拼音（空格分隔） */
  triggerPinyin?: string;
  /** 是否启用 */
  enabled?: boolean;
  /** 事件间隔毫秒 */
  intervalMs?: number;
  /** 拼音容错：允许的最大音节编辑距离；缺省即不改 */
  tolerance?: number;
  /** 按键事件序列 */
  actions?: DirectiveAction[];
  /** 插入文本：缺省不改；空串清除文本回到按键模式；非空设为文本模式 */
  insertText?: string;
}

/** 更新指令：成功文案缺省为通用更新，调用方可按场景覆盖 */
export async function updateDirective(
  id: string,
  patch: DirectivePatch,
  successMessage: string = m.directives_updated(),
): Promise<boolean> {
  return settle(
    await commands
      .updateDirective(
        id,
        patch.name ?? null,
        patch.triggerText ?? null,
        patch.triggerPinyin ?? null,
        patch.enabled ?? null,
        patch.intervalMs ?? null,
        patch.tolerance ?? null,
        patch.actions ?? null,
        patch.insertText ?? null,
      )
      .result(),
    "update directive",
    true,
    successMessage,
  );
}

/** 删除指令 */
export async function deleteDirective(id: string): Promise<boolean> {
  return settle(
    await commands.deleteDirective(id).result(),
    "delete directive",
    true,
    m.directives_delete_done(),
  );
}

/** 移动指令：列表内换位；触顶 / 触底原地不动；成功不弹 toast，避免连续排序刷屏 */
export async function moveDirective(id: string, direction: "up" | "down"): Promise<boolean> {
  return settle(await commands.moveDirective(id, direction).result(), "move directive", false);
}

/** 设置指令启用状态 */
export async function setDirectiveEnabled(id: string, enabled: boolean): Promise<boolean> {
  return updateDirective(
    id,
    { enabled },
    enabled ? m.directives_enable_done() : m.directives_disable_done(),
  );
}

/** 批量设置启用状态：逐条落盘后统一刷新一次；有失败统一报错并返回假 */
export async function setDirectivesEnabled(ids: string[], enabled: boolean): Promise<boolean> {
  let failed = 0;
  for (const id of ids) {
    const result = await commands
      .updateDirective(id, null, null, null, enabled, null, null, null, null)
      .result();
    if (result.status === "error") {
      failed += 1;
      reportCommandFailure("[directives] batch set enabled failed", result.error);
    }
  }
  await refreshDirectives();
  if (failed > 0) {
    toast.error(m.directives_update_failed());
    return false;
  }
  toast.success(enabled ? m.directives_enable_done() : m.directives_disable_done());
  return true;
}

/** 导出文件名建议：英文前缀 + 导出时间戳 */
export function suggestDirectivesFileName(): string {
  return `directives-${formatExportTimestamp()}.json`;
}

/** 导出选中指令到 JSON 文件：弹保存对话框，取消静默返回真 */
export async function exportDirectives(ids: string[]): Promise<boolean> {
  let path: string | null;
  try {
    const { save } = await import("@tauri-apps/plugin-dialog");
    path = await save({
      defaultPath: suggestDirectivesFileName(),
      filters: [{ name: "JSON", extensions: ["json"] }],
    });
  } catch {
    toast.error(m.directives_file_dialog_failed());
    return false;
  }
  if (path == null) {
    return true;
  }
  const result = await commands.exportDirectives(ids, path).result();
  if (result.status === "error") {
    toast.error(m.directives_update_failed());
    reportCommandFailure("[directives] export directives failed", result.error);
    return false;
  }
  toast.success(m.directives_export_saved({ count: result.data }));
  return true;
}

/** 从 JSON 文件导入指令：弹打开对话框，逐条校验失败跳过；成功返回首条 id 供选中 */
export async function importDirectives(): Promise<string | null> {
  let selected: string | string[] | null;
  try {
    const { open } = await import("@tauri-apps/plugin-dialog");
    selected = await open({ multiple: false, filters: [{ name: "JSON", extensions: ["json"] }] });
  } catch {
    toast.error(m.directives_file_dialog_failed());
    return null;
  }
  if (typeof selected !== "string") {
    return null;
  }
  const result = await commands.importDirectives(selected).result();
  if (result.status === "error") {
    toast.error(m.directives_import_invalid());
    reportCommandFailure("[directives] import directives failed", result.error);
    return null;
  }
  toast.success(
    m.directives_import_done({ imported: result.data.imported, skipped: result.data.skipped }),
  );
  await refreshDirectives();
  return result.data.first_id;
}

/** 批量删除：逐条落盘后统一刷新一次；有失败统一报错并返回假 */
export async function deleteDirectives(ids: string[]): Promise<boolean> {
  let failed = 0;
  for (const id of ids) {
    const result = await commands.deleteDirective(id).result();
    if (result.status === "error") {
      failed += 1;
      reportCommandFailure("[directives] batch delete failed", result.error);
    }
  }
  await refreshDirectives();
  if (failed > 0) {
    toast.error(m.directives_update_failed());
    return false;
  }
  toast.success(m.directives_delete_done());
  return true;
}

/** 为触发文本建议拼音；失败上报并返回空，调用方保留原值 */
export async function suggestDirectivePinyin(text: string): Promise<string> {
  return suggestLexiconPinyin(text);
}

/** 触发文本判重键：trim 后精确配对，与后端同口径 */
export function directiveTriggerKey(text: string): string {
  return text.trim();
}

/** 触发文本归一：去 Unicode 标点/符号/空白，大小写与简繁保持原样 */
export function normalizeDirectiveText(text: string): string {
  return text.replace(/[\p{P}\p{S}\s]+/gu, "");
}

/** 触发是否命中已存在（去标点文本或拼音任一命中即真；更新时排除自身）；纯函数，可单测 */
export function isTriggerDuplicate(
  directives: Directive[],
  text: string,
  excludeId?: string,
  pinyin?: string,
): boolean {
  const key = normalizeDirectiveText(text);
  if (
    key !== "" &&
    directives.some((d) => normalizeDirectiveText(d.trigger_text) === key && d.id !== excludeId)
  ) {
    return true;
  }
  const normalized = pinyin == null ? "" : normalizeDirectivePinyin(pinyin);
  return (
    normalized !== "" &&
    directives.some((d) => d.trigger_pinyin === normalized && d.id !== excludeId)
  );
}

/**
 * 按拼音或文本匹配指令：文本去标点精确优先，其次拼音距离择优；仅启用项参与。 纠正设置生效时（总开关开、指令应用开、有选中规则），两侧拼音先同折叠再比距离。
 * 容错取指令自身落盘值与 `len - 1` 的较小值，单字触发词只走精确；展示与历史仍用原文。 建时标点变体判重拦截，存量变体按数组顺序首个胜出。
 */
export function findDirectiveByPinyin(
  directives: Directive[],
  spokenPinyin: string,
  rawText: string,
  correction: PinyinCorrectionSetting | null = null,
): Directive | null {
  const normalizedSpoken = normalizeDirectivePinyin(spokenPinyin);
  const folded = correction == null ? null : correctionSetForDirective(correction);
  const spoken =
    folded == null || folded.size === 0
      ? normalizedSpoken
      : foldPinyinText(normalizedSpoken, folded);
  const spokenText = normalizeDirectiveText(rawText);
  let textHit: Directive | null = null;
  let best: Directive | null = null;
  let bestDistance = Number.POSITIVE_INFINITY;
  for (const directive of directives) {
    if (!directive.enabled) continue;
    if (
      textHit == null &&
      spokenText !== "" &&
      normalizeDirectiveText(directive.trigger_text) === spokenText
    ) {
      textHit = directive;
    }
    const normalizedTrigger = normalizeDirectivePinyin(directive.trigger_pinyin);
    const trigger =
      folded == null || folded.size === 0
        ? normalizedTrigger
        : foldPinyinText(normalizedTrigger, folded);
    if (spoken === "" || trigger === "") continue;
    const distance = pinyinEditDistance(spoken.split(" "), trigger.split(" "));
    if (distance !== 0 && distance > effectiveTolerance(directive)) continue;
    if (distance < bestDistance) {
      best = directive;
      bestDistance = distance;
    }
  }
  return textHit ?? best;
}

/** 音节级编辑距离：增/删/替换一个音节计 1；纯函数，可单测 */
export function pinyinEditDistance(left: string[], right: string[]): number {
  const rows = left.length + 1;
  const cols = right.length + 1;
  const table: number[][] = Array.from({ length: rows }, (_, row) =>
    Array.from({ length: cols }, (_, col) => (row === 0 ? col : col === 0 ? row : 0)),
  );
  for (let row = 1; row < rows; row += 1) {
    for (let col = 1; col < cols; col += 1) {
      const cost = left[row - 1] === right[col - 1] ? 0 : 1;
      table[row][col] = Math.min(
        table[row - 1][col] + 1,
        table[row][col - 1] + 1,
        table[row - 1][col - 1] + cost,
      );
    }
  }
  return table[left.length][right.length];
}

/** 指令生效容错：自身落盘值与 `len - 1` 取小，单字触发词只走精确 */
function effectiveTolerance(directive: Directive): number {
  const trigger = normalizeDirectivePinyin(directive.trigger_pinyin);
  const len = trigger === "" ? 0 : trigger.split(" ").length;
  return Math.min(directive.tolerance ?? 0, Math.max(len - 1, 0));
}

/** 动作序列收尾是否平衡：空序列、有残留按下均为否；纯函数，可单测 */
export function areActionsBalanced(actions: DirectiveAction[]): boolean {
  if (actions.length === 0) return false;
  const held = new SvelteSet<string>();
  for (const action of actions) {
    const key = action.key.trim();
    if (key === "") return false;
    if (action.direction === "press") {
      if (held.has(key)) return false;
      held.add(key);
    } else {
      if (!held.has(key)) return false;
      held.delete(key);
    }
  }
  return held.size === 0;
}

/** 拼音归一：与后端落盘形态同口径（复用词库实现） */
export function normalizeDirectivePinyin(pinyin: string): string {
  return normalizeLexiconPinyin(pinyin);
}
