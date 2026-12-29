// 词库页组件测试：词条批量操作与批量添加。

import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { screen, waitFor, within } from "@testing-library/svelte";
import userEvent from "@testing-library/user-event";
import { m } from "#libs/i18n/paraglide/messages";
import Page from "../../../../../routes/(main)/lexicon/+page.svelte";
import {
  batchCopyMock,
  batchCreateMock,
  batchDeleteMock,
  batchMoveMock,
  batchSetEnabledMock,
  cleanupLexiconPage,
  installLexiconPageDomPolyfills,
  renderReady,
  resetLexiconPageEnv,
  selectWorkGroup,
  suggestPinyinMock,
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

describe("词库页：词条批量操作与批量添加", () => {
  it("无选中时不展示批量操作入口", async () => {
    await renderReady(Page);

    expect(screen.queryByRole("button", { name: /Batch actions/ })).toBeNull();
  });
  it("勾选后批量启用调命令", async () => {
    const user = userEvent.setup();
    await renderReady(Page);
    await selectWorkGroup(user);

    const row = screen.getByText("成长").closest("div.rounded-lg") as HTMLElement;
    await user.click(within(row).getByRole("checkbox", { name: "成长" }));

    // 批量下拉出现并可操作
    const trigger = screen.getByRole("button", { name: /Batch actions/ });
    expect(trigger).not.toBeNull();
    await user.click(trigger);
    await waitFor(() => {
      expect(screen.getByText("Enable selected")).not.toBeNull();
    });
    await user.click(screen.getByText("Enable selected"));

    expect(batchSetEnabledMock).toHaveBeenCalledWith(["w-w2"], true);
  });
  it("勾选后批量禁用调命令", async () => {
    const user = userEvent.setup();
    await renderReady(Page);
    await selectWorkGroup(user);

    const row = screen.getByText("成长").closest("div.rounded-lg") as HTMLElement;
    await user.click(within(row).getByRole("checkbox", { name: "成长" }));
    await user.click(screen.getByRole("button", { name: /Batch actions/ }));
    await waitFor(() => {
      expect(screen.getByText("Disable selected")).not.toBeNull();
    });
    await user.click(screen.getByText("Disable selected"));

    expect(batchSetEnabledMock).toHaveBeenCalledWith(["w-w2"], false);
  });
  it("批量删除走二次确认并传选中 id", async () => {
    const user = userEvent.setup();
    await renderReady(Page);
    await selectWorkGroup(user);

    const row = screen.getByText("成长").closest("div.rounded-lg") as HTMLElement;
    await user.click(within(row).getByRole("checkbox", { name: "成长" }));
    await user.click(screen.getByRole("button", { name: /Batch actions/ }));
    await waitFor(() => {
      expect(screen.getByText("Delete selected")).not.toBeNull();
    });
    await user.click(screen.getByText("Delete selected"));

    const dialog = screen.getByRole("alertdialog");
    expect(within(dialog).getByText("Delete selected entries?")).not.toBeNull();
    await user.click(within(dialog).getByRole("button", { name: "Delete" }));

    expect(batchDeleteMock).toHaveBeenCalledWith(["w-w2"]);
  });
  it("批量复制经二级菜单选目标分组并保持选中", async () => {
    const user = userEvent.setup();
    await renderReady(Page);
    await selectWorkGroup(user);

    const row = screen.getByText("成长").closest("div.rounded-lg") as HTMLElement;
    await user.click(within(row).getByRole("checkbox", { name: "成长" }));
    await user.click(screen.getByRole("button", { name: /Batch actions/ }));
    await waitFor(() => {
      expect(screen.getByText("Copy selected to")).not.toBeNull();
    });
    await user.hover(screen.getByText("Copy selected to"));
    await waitFor(() => {
      expect(screen.getByText("方言 (1)")).not.toBeNull();
    });
    // 当前分组不在目标列表中，全局组在
    expect(screen.queryByText("工作 (2)")).toBeNull();
    expect(screen.getByText("Global lexicon (1)")).not.toBeNull();
    await user.click(screen.getByText("方言 (1)"));

    expect(batchCopyMock).toHaveBeenCalledWith(["w-w2"], "g-dialect");
    // 复制保留选中：批量入口仍在
    await waitFor(() => {
      expect(screen.getByRole("button", { name: /Batch actions \(1\)/ })).not.toBeNull();
    });
  });
  it("批量转移经二级菜单选目标分组并清空选中", async () => {
    const user = userEvent.setup();
    await renderReady(Page);
    await selectWorkGroup(user);

    const row = screen.getByText("成长").closest("div.rounded-lg") as HTMLElement;
    await user.click(within(row).getByRole("checkbox", { name: "成长" }));
    await user.click(screen.getByRole("button", { name: /Batch actions/ }));
    await waitFor(() => {
      expect(screen.getByText("Move selected to")).not.toBeNull();
    });
    await user.hover(screen.getByText("Move selected to"));
    await waitFor(() => {
      expect(screen.getByText("方言 (1)")).not.toBeNull();
    });
    await user.click(screen.getByText("方言 (1)"));

    expect(batchMoveMock).toHaveBeenCalledWith(["w-w2"], "g-dialect");
    // 转移清空选中：批量入口消失
    await waitFor(() => {
      expect(screen.queryByRole("button", { name: /Batch actions/ })).toBeNull();
    });
  });
  it("选择菜单选中全部可见词条", async () => {
    const user = userEvent.setup();
    await renderReady(Page);
    await selectWorkGroup(user);

    await user.click(screen.getByRole("button", { name: "Selection" }));
    await waitFor(() => {
      expect(screen.getByText("Select all")).not.toBeNull();
    });
    await user.click(screen.getByText("Select all"));

    await waitFor(() => {
      expect(screen.getByRole("button", { name: /Batch actions \(2\)/ })).not.toBeNull();
    });
  });
  it("选择菜单清空全组词条走二次确认", async () => {
    const user = userEvent.setup();
    await renderReady(Page);

    // 先切到工作组再清空整组
    await selectWorkGroup(user);
    await user.click(screen.getByRole("button", { name: "Selection" }));
    await waitFor(() => {
      expect(screen.getByText("Clear all entries")).not.toBeNull();
    });
    await user.click(screen.getByText("Clear all entries"));

    const dialog = await screen.findByRole("alertdialog");
    expect(within(dialog).getByText("Clear all entries?")).not.toBeNull();
    await user.click(
      within(dialog).getByRole("button", { name: m.lexicon_delete_all_entries({ count: 2 }) }),
    );

    expect(batchDeleteMock).toHaveBeenCalledWith(["w-w1", "w-w2"]);
  });
  it("批量添加按钮打开批量添加弹窗", async () => {
    const user = userEvent.setup();
    await renderReady(Page);

    await selectWorkGroup(user);
    await user.click(screen.getByRole("button", { name: /Batch add/ }));

    await waitFor(() => {
      expect(screen.getByText(/Separate entries with spaces/)).not.toBeNull();
    });
    expect(screen.getByLabelText("Entry list")).not.toBeNull();
  });
  it("批量添加解析去重并按词音对落盘", async () => {
    const user = userEvent.setup();
    suggestPinyinMock.mockImplementation(async (text: string) =>
      text === "成长" ? "cheng zhang" : "ce shi",
    );
    await renderReady(Page);

    await selectWorkGroup(user);
    await user.click(screen.getByRole("button", { name: /Batch add/ }));

    // 成长已在工作组存在（同词同音跳过），测试为新词
    await user.type(screen.getByLabelText("Entry list"), "成长 测试");
    await waitFor(
      () => {
        expect(screen.getByText("1 to add, 1 duplicates skipped")).not.toBeNull();
      },
      { timeout: 3000 },
    );
    await user.click(screen.getByRole("button", { name: "Save" }));

    expect(batchCreateMock).toHaveBeenCalledWith("g-work", [
      { text: "成长", pinyin: "cheng zhang" },
      { text: "测试", pinyin: "ce shi" },
    ]);
  });
});
