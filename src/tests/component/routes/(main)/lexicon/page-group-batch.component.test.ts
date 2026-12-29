// 词库页组件测试：分组调整与批量操作。

import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { screen, waitFor, within } from "@testing-library/svelte";
import userEvent from "@testing-library/user-event";
import Page from "../../../../../routes/(main)/lexicon/+page.svelte";
import {
  batchDeleteGroupsMock,
  batchSetGroupsMock,
  cleanupLexiconPage,
  installLexiconPageDomPolyfills,
  moveGroupMock,
  renderReady,
  resetLexiconPageEnv,
  waitForMenuClose,
} from "./page-fixture";

vi.mock("#libs/hooks/lexicon.svelte", async (importOriginal) => {
  const actual = await importOriginal<typeof import("#libs/hooks/lexicon.svelte")>();
  const fixture = await import("./page-fixture");
  return { ...actual, ...fixture.lexiconMockOverrides };
});

vi.mock("#libs/utils/toast", async () => {
  const { toastMocks } = await import("./page-fixture");
  return { toast: toastMocks };
});

installLexiconPageDomPolyfills();

beforeEach(() => {
  resetLexiconPageEnv();
});

afterEach(() => {
  cleanupLexiconPage();
});

describe("词库页：分组调整与批量操作", () => {
  it("正常模式无排序入口，调整模式上移分组调命令", async () => {
    const user = userEvent.setup();
    await renderReady(Page);

    // 正常模式：分组行无上移/下移按钮
    expect(screen.queryByRole("button", { name: "Move group up" })).toBeNull();
    expect(screen.queryByRole("button", { name: "Move group down" })).toBeNull();

    // 调整模式：方言组在末位，可上移
    await user.click(screen.getByRole("button", { name: "Adjust list" }));
    const dialectRow = screen.getByText("方言").closest("div.rounded-lg") as HTMLElement;
    await user.click(within(dialectRow).getByRole("button", { name: "Move group up" }));

    expect(moveGroupMock).toHaveBeenCalledWith("g-dialect", "up");
  });
  it("调整模式紧随全局组的分组上移禁用", async () => {
    const user = userEvent.setup();
    await renderReady(Page);

    await user.click(screen.getByRole("button", { name: "Adjust list" }));
    const workRow = screen.getByText("工作").closest("div.rounded-lg") as HTMLElement;
    expect(
      (within(workRow).getByRole("button", { name: "Move group up" }) as HTMLButtonElement)
        .disabled,
    ).toBe(true);
    expect(
      (within(workRow).getByRole("button", { name: "Move group down" }) as HTMLButtonElement)
        .disabled,
    ).toBe(false);
  });
  it("调整模式末位分组下移禁用", async () => {
    const user = userEvent.setup();
    await renderReady(Page);

    await user.click(screen.getByRole("button", { name: "Adjust list" }));
    const dialectRow = screen.getByText("方言").closest("div.rounded-lg") as HTMLElement;
    expect(
      (within(dialectRow).getByRole("button", { name: "Move group down" }) as HTMLButtonElement)
        .disabled,
    ).toBe(true);
    expect(
      (within(dialectRow).getByRole("button", { name: "Move group up" }) as HTMLButtonElement)
        .disabled,
    ).toBe(false);
  });
  it("调整模式切换显隐与全局组不可勾选", async () => {
    const user = userEvent.setup();
    await renderReady(Page);

    await user.click(screen.getByRole("button", { name: "Adjust list" }));

    // 新建表单收起，替换为全选复选框 + 完成按钮；无勾选时批量按钮不出现
    expect(screen.queryByRole("button", { name: "New group" })).toBeNull();
    expect(screen.queryByPlaceholderText("Group name")).toBeNull();
    expect(screen.getByRole("checkbox", { name: "Select all" })).not.toBeNull();
    expect(screen.getByText("0 selected")).not.toBeNull();
    expect(screen.getByRole("button", { name: "Done" })).not.toBeNull();
    expect(screen.queryByRole("button", { name: "Batch actions" })).toBeNull();
    // 行内开关与重命名/更多收起（限定分组行内，右侧词条开关不受影响），全局组复选框禁用
    for (const name of ["Global lexicon", "工作", "方言"]) {
      const row = screen.getByText(name).closest("div.rounded-lg") as HTMLElement;
      expect(within(row).queryByRole("switch")).toBeNull();
      expect(within(row).queryByRole("button", { name: "More actions" })).toBeNull();
      expect(within(row).queryByRole("button", { name: "Rename" })).toBeNull();
    }
    const globalRow = screen.getByText("Global lexicon").closest("div.rounded-lg") as HTMLElement;
    expect((within(globalRow).getByRole("checkbox") as HTMLButtonElement).disabled).toBe(true);
    // 非全局组行出现上移/下移，全局组行没有
    expect(within(globalRow).queryByRole("button", { name: "Move group up" })).toBeNull();
    expect(screen.getAllByRole("button", { name: "Move group up" }).length).toBe(2);

    await user.click(screen.getByRole("button", { name: "Done" }));

    // 退出后恢复正常模式：新建表单与分组行开关恢复
    expect(screen.getByRole("button", { name: "New group" })).not.toBeNull();
    expect(screen.queryByRole("checkbox", { name: "Select all" })).toBeNull();
    const workRow = screen.getByText("工作").closest("div.rounded-lg") as HTMLElement;
    expect(within(workRow).getByRole("switch")).not.toBeNull();
  });
  it("分组全选排除全局组且批量启用调命令", async () => {
    const user = userEvent.setup();
    await renderReady(Page);

    await user.click(screen.getByRole("button", { name: "Adjust list" }));
    await user.click(screen.getByRole("checkbox", { name: "Select all" }));
    // 全局组被排除：只选中两个用户分组
    expect(screen.getByText("2 selected")).not.toBeNull();
    await user.click(screen.getByRole("button", { name: "Batch actions" }));
    await waitFor(() => {
      expect(screen.getByText("Enable selected")).not.toBeNull();
    });
    await user.click(screen.getByText("Enable selected"));

    expect(batchSetGroupsMock).toHaveBeenCalledWith(["g-work", "g-dialect"], true);
    await waitForMenuClose();
  });
  it("分组批量删除走二次确认并传选中 id", async () => {
    const user = userEvent.setup();
    await renderReady(Page);

    await user.click(screen.getByRole("button", { name: "Adjust list" }));
    await user.click(screen.getByRole("checkbox", { name: "工作" }));
    await user.click(screen.getByRole("checkbox", { name: "方言" }));
    await user.click(screen.getByRole("button", { name: "Batch actions" }));
    await waitFor(() => {
      expect(screen.getByText("Delete selected")).not.toBeNull();
    });
    await user.click(screen.getByText("Delete selected"));

    const dialog = screen.getByRole("alertdialog");
    expect(within(dialog).getByText("Delete 2 groups?")).not.toBeNull();
    await user.click(within(dialog).getByRole("button", { name: "Delete" }));

    expect(batchDeleteGroupsMock).toHaveBeenCalledWith(["g-work", "g-dialect"]);
  });
});
