// 指令页组件测试共享 fixture：mock 对象、状态重置、DOM 桩与交互辅助。

import { cleanup, render, screen, waitFor, within } from "@testing-library/svelte";
import type userEvent from "@testing-library/user-event";
import { expect, vi } from "vitest";
import type { Directive } from "#libs/commands/types";

export const refreshMock = vi.fn();
export const createMock = vi.fn();
export const updateMock = vi.fn();
export const deleteMock = vi.fn();
export const moveMock = vi.fn();
export const enableMock = vi.fn();
export const batchEnableMock = vi.fn();
export const batchDeleteMock = vi.fn();
export const exportMock = vi.fn();
export const importMock = vi.fn();
export const suggestMock = vi.fn();
export const toastMocks = { success: vi.fn(), error: vi.fn(), info: vi.fn() };
export const directiveStateMock: { value: Directive[] } = { value: [] };

export function makeDirective(partial: Partial<Directive> & { id: string }): Directive {
  return {
    name: "测试",
    trigger_text: "打开记事本",
    trigger_pinyin: "da kai ji shi ben",
    enabled: true,
    interval_ms: 50,
    actions: [
      { key: "Control", direction: "press" },
      { key: "C", direction: "press" },
      { key: "C", direction: "release" },
      { key: "Control", direction: "release" },
    ],
    ...partial,
  };
}

export const directiveMockOverrides = {
  directiveState: directiveStateMock,
  refreshDirectives: refreshMock,
  createDirective: createMock,
  updateDirective: updateMock,
  deleteDirective: deleteMock,
  moveDirective: moveMock,
  setDirectiveEnabled: enableMock,
  setDirectivesEnabled: batchEnableMock,
  deleteDirectives: batchDeleteMock,
  exportDirectives: exportMock,
  importDirectives: importMock,
  suggestDirectivePinyin: suggestMock,
};

/** 安装 bits-ui 在 jsdom 下缺失的浏览器 API */
export function installDirectivePageDomPolyfills(): void {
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

export function resetDirectivePageEnv(): void {
  vi.clearAllMocks();
  directiveStateMock.value = [
    makeDirective({ id: "d-1", name: "记事本", trigger_text: "打开记事本" }),
    makeDirective({
      id: "d-2",
      name: "计算器",
      trigger_text: "打开计算器",
      trigger_pinyin: "da kai ji suan qi",
      enabled: false,
    }),
  ];
  refreshMock.mockResolvedValue(true);
  createMock.mockResolvedValue(true);
  updateMock.mockResolvedValue(true);
  deleteMock.mockResolvedValue(true);
  moveMock.mockResolvedValue(true);
  enableMock.mockResolvedValue(true);
  batchEnableMock.mockResolvedValue(true);
  batchDeleteMock.mockResolvedValue(true);
  exportMock.mockResolvedValue(true);
  importMock.mockResolvedValue(null);
  suggestMock.mockResolvedValue("fu zhi");
}

export function cleanupDirectivePage(): void {
  cleanup();
  document.body.removeAttribute("style");
}

/** 渲染并等到首次水合完成（加载门控消退） */
export async function renderReady(Page: Parameters<typeof render>[0]): Promise<void> {
  render(Page);
  await waitFor(() => {
    expect(screen.queryByText("Loading directives…")).toBeNull();
  });
}

/** 等下拉菜单完全关闭：bits-ui 菜单打开时锁 body 的 pointer-events，退出动画结束才释放 */
export async function waitForMenuClose(): Promise<void> {
  await waitFor(() => {
    expect(document.body.style.pointerEvents).not.toBe("none");
  });
}

/** 新建弹窗走到按键步：填触发词后下一步 */
export async function gotoKeysStep(
  user: ReturnType<typeof userEvent.setup>,
): Promise<ReturnType<typeof within>> {
  await user.click(screen.getByRole("button", { name: "New directive" }));
  await waitFor(() => {
    expect(screen.getByRole("button", { name: "Next" })).not.toBeNull();
  });
  const dialog = screen.getByRole("dialog");
  const dialogScope = within(dialog);
  await user.type(dialogScope.getByLabelText("Name"), "复制");
  await user.type(dialogScope.getByLabelText("Trigger text"), "复制");
  await user.click(dialogScope.getByRole("button", { name: "Next" }));
  await waitFor(() => {
    expect(dialogScope.getByText("Action sequence (0)")).not.toBeNull();
  });
  return dialogScope;
}
