// 词库的前端内存态：分组 + 词条 + 生效组 id 一次拉全，页面内按组筛选；
// 写操作经命令落盘后用返回快照回写——不为省一次 IPC 而复刻读取路径。
import { SvelteSet } from "svelte/reactivity";
import commands from "#libs/commands";
import { reportCommandFailure } from "#libs/commands/cores";
import type { LexiconImportSummary, LexiconSnapshot } from "#libs/commands/types";
import { m } from "#libs/i18n/paraglide/messages";
import { toast } from "#libs/utils/toast";
import { formatExportTimestamp } from "#libs/utils/format";
import { groupLabel, normalizeLexiconPinyin } from "#libs/hooks/lexicon-view";

export {
  DEFAULT_LEXICON_FILTER,
  DEFAULT_LEXICON_SORT,
  LEXICON_BATCH_ADD_LIMIT,
  LEXICON_FILTER_STORAGE_KEY,
  LEXICON_SORT_STORAGE_KEY,
  entriesOfGroup,
  filterLexiconEntries,
  groupLabel,
  isLexiconFilterMode,
  isLexiconSortMode,
  loadLexiconFilterMode,
  loadLexiconSortMode,
  normalizeLexiconPinyin,
  parseBatchEntryTexts,
  saveLexiconFilterMode,
  saveLexiconSortMode,
  sortLexiconEntries,
  type LexiconFilterMode,
  type LexiconSortMode,
} from "#libs/hooks/lexicon-view";

/** 词库快照缺省值：空分组 + 空词条 + 空生效集（仅全局组生效） */
const EMPTY_SNAPSHOT: LexiconSnapshot = {
  version: 1,
  groups: [],
  entries: [],
  active_group_ids: [],
};

/** 跨页面共享的词库状态；首帧水合前为空快照 */
export const lexiconState = $state<{ value: LexiconSnapshot }>({ value: EMPTY_SNAPSHOT });

/** 拉取词库快照；失败上报并返回假，调用方按此分支 */
export async function refreshLexicon(): Promise<boolean> {
  const result = await commands.listLexicon().result();
  if (result.status === "error") {
    reportCommandFailure("[lexicon] failed to load lexicon", result.error);
    return false;
  }
  lexiconState.value = result.data;
  return true;
}

/** 同步快照并提示成功；调用方按返回值决定是否收起表单 */
async function settle<T>(
  result: { status: "ok"; data: T } | { status: "error"; error: unknown },
  onOk: (data: T) => void,
  scope: string,
  successMessage: string = m.lexicon_updated(),
): Promise<boolean> {
  if (result.status === "error") {
    toast.error(m.lexicon_update_failed());
    reportCommandFailure(`[lexicon] ${scope} failed`, result.error);
    return false;
  }
  onOk(result.data);
  toast.success(successMessage);
  await refreshLexicon();
  return true;
}

/** 新建分组：成功返回新建 id（调用方选中），失败返回空 */
export async function createLexiconGroup(name: string): Promise<string | null> {
  const result = await commands.createLexiconGroup(name).result();
  if (result.status === "error") {
    toast.error(m.lexicon_update_failed());
    reportCommandFailure("[lexicon] create group failed", result.error);
    return null;
  }
  await refreshLexicon();
  toast.success(m.lexicon_group_create_done());
  return result.data.id;
}

/** 重命名分组；全局组由后端拒绝 */
export async function renameLexiconGroup(id: string, name: string): Promise<boolean> {
  return settle(await commands.renameLexiconGroup(id, name).result(), () => {}, "rename group");
}

/** 删除分组；级联删词条，删的是生效分组则将其移出生效集 */
export async function deleteLexiconGroup(id: string): Promise<boolean> {
  return settle(
    await commands.deleteLexiconGroup(id).result(),
    () => {},
    "delete group",
    m.lexicon_group_delete_done(),
  );
}

/** 移动分组：仅在用户分组之间换位，全局组恒置顶；触顶 / 触底原地不动 */
export async function moveLexiconGroup(id: string, direction: "up" | "down"): Promise<boolean> {
  return settle(await commands.moveLexiconGroup(id, direction).result(), () => {}, "move group");
}

/** 批量设置分组启用状态：一次算好生效集、一次落盘刷新；全局组恒生效，调用方须排除 */
export async function batchSetLexiconGroupsEnabled(
  ids: string[],
  enabled: boolean,
): Promise<boolean> {
  const current = lexiconState.value.active_group_ids;
  const next = enabled
    ? [...current, ...ids.filter((id) => !current.includes(id))]
    : current.filter((active) => !ids.includes(active));
  return settle(
    await commands.setActiveLexiconGroups(next).result(),
    () => {},
    "batch set active groups",
    enabled ? m.lexicon_group_enable_done() : m.lexicon_group_disable_done(),
  );
}

/** 批量删除分组：逐条落盘后统一刷新一次；级联删词条，有失败统一报错并返回假 */
export async function batchDeleteLexiconGroups(ids: string[]): Promise<boolean> {
  let failed = 0;
  for (const id of ids) {
    const result = await commands.deleteLexiconGroup(id).result();
    if (result.status === "error") {
      failed += 1;
      reportCommandFailure("[lexicon] batch delete group failed", result.error);
    }
  }
  await refreshLexicon();
  if (failed > 0) {
    toast.error(m.lexicon_update_failed());
    return false;
  }
  toast.success(m.lexicon_group_delete_done());
  return true;
}

/** 设置分组启用状态：增删生效集后整包落盘；全局组恒生效，不进集合 */
export async function setLexiconGroupEnabled(id: string, enabled: boolean): Promise<boolean> {
  const current = lexiconState.value.active_group_ids;
  const next = enabled
    ? [...current.filter((active) => active !== id), id]
    : current.filter((active) => active !== id);
  return settle(
    await commands.setActiveLexiconGroups(next).result(),
    () => {},
    "set active groups",
    enabled ? m.lexicon_group_enable_done() : m.lexicon_group_disable_done(),
  );
}

/** 新建词条输入：拼音缺省时后端自动建议 */
export interface NewLexiconEntry {
  /** 所属分组 id */
  groupId: string;
  /** 词面 */
  text: string;
  /** 拼音（空格分隔），缺省自动建议 */
  pinyin?: string;
  /** 权重，缺省 0 */
  weight?: number;
  /** 是否启用，缺省 true */
  enabled?: boolean;
}

/** 新建词条 */
export async function createLexiconEntry(input: NewLexiconEntry): Promise<boolean> {
  return settle(
    await commands
      .createLexiconEntry(
        input.groupId,
        input.text,
        input.pinyin ?? null,
        input.weight ?? null,
        input.enabled ?? null,
      )
      .result(),
    () => {},
    "create entry",
    m.lexicon_entry_create_done(),
  );
}

/** 更新词条输入：各字段缺省即不改 */
export interface LexiconEntryPatch {
  /** 移动到分组 */
  groupId?: string;
  /** 词面 */
  text?: string;
  /** 拼音（空格分隔） */
  pinyin?: string;
  /** 权重 */
  weight?: number;
  /** 是否启用 */
  enabled?: boolean;
}

/** 更新词条：成功文案缺省为通用更新，调用方可按场景覆盖 */
export async function updateLexiconEntry(
  id: string,
  patch: LexiconEntryPatch,
  successMessage: string = m.lexicon_updated(),
): Promise<boolean> {
  return settle(
    await commands
      .updateLexiconEntry(
        id,
        patch.groupId ?? null,
        patch.text ?? null,
        patch.pinyin ?? null,
        patch.weight ?? null,
        patch.enabled ?? null,
      )
      .result(),
    () => {},
    "update entry",
    successMessage,
  );
}

/** 删除词条 */
export async function deleteLexiconEntry(id: string): Promise<boolean> {
  return settle(
    await commands.deleteLexiconEntry(id).result(),
    () => {},
    "delete entry",
    m.lexicon_entry_delete_done(),
  );
}

/** 批量删除词条：单事务全有或全无，一次刷新、一次提示 */
export async function batchDeleteLexiconEntries(ids: string[]): Promise<boolean> {
  const result = await commands.batchDeleteLexiconEntries(ids).result();
  if (result.status === "error") {
    toast.error(m.lexicon_update_failed());
    reportCommandFailure("[lexicon] batch delete failed", result.error);
    return false;
  }
  await refreshLexicon();
  toast.success(m.lexicon_entry_delete_done());
  return true;
}

/** 批量启用 / 禁用词条：单事务全有或全无，一次刷新、一次提示 */
export async function batchSetLexiconEntriesEnabled(
  ids: string[],
  enabled: boolean,
): Promise<boolean> {
  const result = await commands.batchSetLexiconEntriesEnabled(ids, enabled).result();
  if (result.status === "error") {
    toast.error(m.lexicon_update_failed());
    reportCommandFailure("[lexicon] batch enable failed", result.error);
    return false;
  }
  await refreshLexicon();
  toast.success(enabled ? m.lexicon_entry_enable_done() : m.lexicon_entry_disable_done());
  return true;
}

/** 批量复制 / 转移的结果：写入数、目标组重复跳过数、整体是否成功 */
export interface BatchCopyLexiconResult {
  /** 成功写入目标分组数 */
  copied: number;
  /** 目标组内（词面 + 归一拼音）命中已存在而跳过数 */
  skipped: number;
  /** 无落盘失败即真 */
  ok: boolean;
}

/** 批量复制 / 转移的落盘共用：失败上报并返回假，成功刷新并按调用方文案提示 */
async function settleBatchCopy(
  save: () => Promise<
    | { status: "ok"; data: { copied: number; skipped: number } }
    | { status: "error"; error: unknown }
  >,
  scope: string,
  targetName: string,
  copiedMessage: (args: { count: number; skipped: number; name: string }) => string,
): Promise<BatchCopyLexiconResult> {
  const result = await save();
  if (result.status === "error") {
    toast.error(m.lexicon_update_failed());
    reportCommandFailure(`[lexicon] ${scope} failed`, result.error);
    return { copied: 0, skipped: 0, ok: false };
  }
  await refreshLexicon();
  toast.success(
    copiedMessage({ count: result.data.copied, skipped: result.data.skipped, name: targetName }),
  );
  return { copied: result.data.copied, skipped: result.data.skipped, ok: true };
}

/** 批量复制词条到其他分组：源词条原样保留，一次刷新、一次汇总提示 */
export async function batchCopyLexiconEntries(
  ids: string[],
  targetGroupId: string,
): Promise<BatchCopyLexiconResult> {
  const targetName = groupLabelOf(targetGroupId);
  return settleBatchCopy(
    () => commands.batchCopyLexiconEntries(ids, targetGroupId).result(),
    "batch copy",
    targetName,
    ({ count, skipped, name }) => m.lexicon_batch_copied({ count, skipped, name }),
  );
}

/** 批量转移词条到其他分组：先写入目标组再删源（重复跳过但仍删源），一次刷新、一次汇总提示 */
export async function batchMoveLexiconEntries(
  ids: string[],
  targetGroupId: string,
): Promise<BatchCopyLexiconResult> {
  const targetName = groupLabelOf(targetGroupId);
  return settleBatchCopy(
    () => commands.batchMoveLexiconEntries(ids, targetGroupId).result(),
    "batch move",
    targetName,
    ({ count, skipped, name }) => m.lexicon_batch_moved({ count, skipped, name }),
  );
}

/** 目标分组展示名：快照缺失时回落空串，调用方提示仍可结算 */
function groupLabelOf(groupId: string): string {
  const group = lexiconState.value.groups.find((item) => item.id === groupId);
  return group == null ? "" : groupLabel(group);
}

/** 为词面建议拼音；失败上报并返回空，调用方保留原值 */
export async function suggestLexiconPinyin(text: string): Promise<string> {
  const result = await commands.suggestLexiconPinyin(text).result();
  if (result.status === "error") {
    reportCommandFailure("[lexicon] suggest pinyin failed", result.error);
    return "";
  }
  return result.data;
}

/** 批量添加的待创建词条：词面 + 已解析拼音 */
export interface BatchEntryDraft {
  /** 词面 */
  text: string;
  /** 拼音（空格分隔），空串表示建议失败、交由后端再定夺 */
  pinyin: string;
}

/** 批量添加结果：创建数、组内重复跳过数、整体是否成功 */
export interface BatchCreateLexiconResult {
  /** 成功落盘数 */
  created: number;
  /** 组内（词面 + 归一化拼音）命中已存在而跳过数 */
  skipped: number;
  /** 无落盘失败即真 */
  ok: boolean;
}

/** 组内判重键：词面与归一化拼音精确配对，不忽略大小写 */
function lexiconEntryKey(text: string, pinyin: string): string {
  return `${text}\n${normalizeLexiconPinyin(pinyin)}`;
}

/** 批量添加词条：组内配对判重后逐条落盘，统一刷新、一次汇总提示 */
export async function batchCreateLexiconEntries(
  groupId: string,
  drafts: BatchEntryDraft[],
): Promise<BatchCreateLexiconResult> {
  const existing = new SvelteSet(
    lexiconState.value.entries
      .filter((entry) => entry.group_id === groupId)
      .map((entry) => lexiconEntryKey(entry.text, entry.pinyin)),
  );
  let created = 0;
  let skipped = 0;
  let failed = 0;
  for (const draft of drafts) {
    const key = lexiconEntryKey(draft.text, draft.pinyin);
    if (existing.has(key)) {
      skipped += 1;
      continue;
    }
    const pinyin = normalizeLexiconPinyin(draft.pinyin);
    const result = await commands
      .createLexiconEntry(groupId, draft.text, pinyin === "" ? null : pinyin, null, null)
      .result();
    if (result.status === "error") {
      failed += 1;
      reportCommandFailure("[lexicon] batch create failed", result.error);
      continue;
    }
    existing.add(key);
    created += 1;
  }
  await refreshLexicon();
  if (failed > 0) {
    toast.error(m.lexicon_update_failed());
    return { created, skipped, ok: false };
  }
  if (created > 0) {
    toast.success(m.lexicon_batch_added({ count: created, skipped }));
  } else {
    toast.info(m.lexicon_entry_exists());
  }
  return { created, skipped, ok: true };
}

/** 导出文件名建议：英文前缀 + 导出时间戳 */
export function suggestLexiconFileName(): string {
  return `lexicon-${formatExportTimestamp()}.json`;
}

/** 导出分组到 JSON 文件：弹保存对话框，取消静默返回真 */
export async function exportLexiconGroup(groupId: string): Promise<boolean> {
  let path: string | null;
  try {
    const { save } = await import("@tauri-apps/plugin-dialog");
    path = await save({
      defaultPath: suggestLexiconFileName(),
      filters: [{ name: "JSON", extensions: ["json"] }],
    });
  } catch {
    toast.error(m.lexicon_file_dialog_failed());
    return false;
  }
  if (path == null) {
    return true;
  }
  const result = await commands.exportLexiconGroup(groupId, path).result();
  if (result.status === "error") {
    toast.error(m.lexicon_update_failed());
    reportCommandFailure("[lexicon] export group failed", result.error);
    return false;
  }
  toast.success(m.lexicon_export_saved({ count: result.data }));
  return true;
}

/** 从 JSON 文件导入分组：弹打开对话框，成功返回摘要供切组查看，取消或失败返回空 */
export async function importLexiconGroup(): Promise<LexiconImportSummary | null> {
  let selected: string | string[] | null;
  try {
    const { open } = await import("@tauri-apps/plugin-dialog");
    selected = await open({ multiple: false, filters: [{ name: "JSON", extensions: ["json"] }] });
  } catch {
    toast.error(m.lexicon_file_dialog_failed());
    return null;
  }
  if (typeof selected !== "string") {
    return null;
  }
  const result = await commands.importLexiconGroup(selected).result();
  if (result.status === "error") {
    toast.error(m.lexicon_import_invalid());
    reportCommandFailure("[lexicon] import group failed", result.error);
    return null;
  }
  toast.success(
    m.lexicon_import_done({
      name: result.data.name,
      count: result.data.created,
      skipped: result.data.skipped,
    }),
  );
  await refreshLexicon();
  return result.data;
}
