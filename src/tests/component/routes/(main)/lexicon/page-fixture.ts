// 词库页组件测试共享 fixture：mock 对象、状态重置、DOM 桩与交互辅助。

import { cleanup, render, screen, waitFor, within } from "@testing-library/svelte";
import type userEvent from "@testing-library/user-event";
import { expect, vi } from "vitest";
import type { LexiconEntry, LexiconGroup } from "#libs/commands/types";

export const refreshLexiconMock = vi.fn();
export const createGroupMock = vi.fn();
export const renameGroupMock = vi.fn();
export const deleteGroupMock = vi.fn();
export const setGroupsMock = vi.fn();
export const createEntryMock = vi.fn();
export const updateEntryMock = vi.fn();
export const deleteEntryMock = vi.fn();
export const batchDeleteMock = vi.fn();
export const batchCopyMock = vi.fn();
export const batchMoveMock = vi.fn();
export const batchCreateMock = vi.fn();
export const exportGroupMock = vi.fn();
export const importGroupMock = vi.fn();
export const batchSetEnabledMock = vi.fn();
export const batchSetGroupsMock = vi.fn();
export const batchDeleteGroupsMock = vi.fn();
export const moveGroupMock = vi.fn();
export const suggestPinyinMock = vi.fn();
export const toastMocks = { success: vi.fn(), error: vi.fn(), info: vi.fn() };
export const lexiconStateMock: {
  value: {
    version: number;
    groups: LexiconGroup[];
    entries: LexiconEntry[];
    active_group_ids: string[];
  };
} = {
  value: { version: 1, groups: [], entries: [], active_group_ids: [] },
};

export const globalGroup: LexiconGroup = { id: "global", name: "", is_global: true };
export const workGroup: LexiconGroup = { id: "g-work", name: "工作", is_global: false };
export const dialectGroup: LexiconGroup = { id: "g-dialect", name: "方言", is_global: false };

export function makeEntry(partial: Partial<LexiconEntry> & { id: string }): LexiconEntry {
  return {
    group_id: "global",
    text: "测试",
    pinyin: "ce shi",
    weight: 0,
    enabled: true,
    ...partial,
  };
}

export const lexiconMockOverrides = {
  lexiconState: lexiconStateMock,
  refreshLexicon: refreshLexiconMock,
  createLexiconGroup: createGroupMock,
  renameLexiconGroup: renameGroupMock,
  deleteLexiconGroup: deleteGroupMock,
  setLexiconGroupEnabled: setGroupsMock,
  createLexiconEntry: createEntryMock,
  updateLexiconEntry: updateEntryMock,
  deleteLexiconEntry: deleteEntryMock,
  batchDeleteLexiconEntries: batchDeleteMock,
  batchCopyLexiconEntries: batchCopyMock,
  batchMoveLexiconEntries: batchMoveMock,
  batchCreateLexiconEntries: batchCreateMock,
  exportLexiconGroup: exportGroupMock,
  importLexiconGroup: importGroupMock,
  batchSetLexiconEntriesEnabled: batchSetEnabledMock,
  batchSetLexiconGroupsEnabled: batchSetGroupsMock,
  batchDeleteLexiconGroups: batchDeleteGroupsMock,
  moveLexiconGroup: moveGroupMock,
  suggestLexiconPinyin: suggestPinyinMock,
};

/** 安装 bits-ui 在 jsdom 下缺失的浏览器 API */
export function installLexiconPageDomPolyfills(): void {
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
}

export function resetLexiconPageEnv(): void {
  vi.clearAllMocks();
  localStorage.clear();
  lexiconStateMock.value = {
    version: 1,
    groups: [globalGroup, workGroup, dialectGroup],
    entries: [
      makeEntry({ id: "w-g1", text: "权力", pinyin: "quan li", weight: 5 }),
      makeEntry({ id: "w-w1", group_id: "g-work", text: "在", pinyin: "zai", weight: 0 }),
      makeEntry({ id: "w-w2", group_id: "g-work", text: "成长", pinyin: "cheng zhang", weight: 0 }),
      makeEntry({ id: "w-d1", group_id: "g-dialect", text: "覅", pinyin: "fiao", weight: 0 }),
    ],
    active_group_ids: ["g-work"],
  };
  refreshLexiconMock.mockResolvedValue(true);
  createGroupMock.mockResolvedValue("g-new");
  renameGroupMock.mockResolvedValue(true);
  deleteGroupMock.mockResolvedValue(true);
  setGroupsMock.mockResolvedValue(true);
  createEntryMock.mockResolvedValue(true);
  updateEntryMock.mockResolvedValue(true);
  deleteEntryMock.mockResolvedValue(true);
  batchDeleteMock.mockResolvedValue(true);
  batchCopyMock.mockResolvedValue({ copied: 1, skipped: 0, ok: true });
  batchMoveMock.mockResolvedValue({ copied: 1, skipped: 0, ok: true });
  batchCreateMock.mockResolvedValue({ created: 1, skipped: 1, ok: true });
  exportGroupMock.mockResolvedValue(true);
  importGroupMock.mockResolvedValue({ id: "g-new", name: "导入", created: 2, skipped: 0 });
  batchSetEnabledMock.mockResolvedValue(true);
  batchSetGroupsMock.mockResolvedValue(true);
  batchDeleteGroupsMock.mockResolvedValue(true);
  moveGroupMock.mockResolvedValue(true);
  suggestPinyinMock.mockResolvedValue("quan li");
}

export function cleanupLexiconPage(): void {
  cleanup();
  document.body.removeAttribute("style");
}

/** 渲染并等到首次水合完成（加载门控消退） */
export async function renderReady(Page: Parameters<typeof render>[0]): Promise<void> {
  render(Page);
  await waitFor(() => {
    expect(refreshLexiconMock).toHaveBeenCalled();
    expect(screen.queryByText("Loading lexicon…")).toBeNull();
  });
}

/** 切到工作组：多数用例在工作组词条上操作 */
export async function selectWorkGroup(user: ReturnType<typeof userEvent.setup>): Promise<void> {
  const row = screen.getByText("工作").closest("div.rounded-lg") as HTMLElement;
  await user.click(within(row).getByRole("button", { name: /工作/ }));
}

/** 等下拉菜单完全关闭：bits-ui 菜单打开时锁 body 的 pointer-events，退出动画结束才释放 */
export async function waitForMenuClose(): Promise<void> {
  await waitFor(() => {
    expect(document.body.style.pointerEvents).not.toBe("none");
  });
}
