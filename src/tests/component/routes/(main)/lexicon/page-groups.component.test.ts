// 词库页组件测试：分组与加载。

import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { render, screen, waitFor, within } from "@testing-library/svelte";
import userEvent from "@testing-library/user-event";
import Page from "../../../../../routes/(main)/lexicon/+page.svelte";
import {
  cleanupLexiconPage,
  createGroupMock,
  deleteGroupMock,
  exportGroupMock,
  globalGroup,
  importGroupMock,
  installLexiconPageDomPolyfills,
  lexiconStateMock,
  refreshLexiconMock,
  renameGroupMock,
  renderReady,
  resetLexiconPageEnv,
  selectWorkGroup,
  setGroupsMock,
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

describe("词库页：分组与加载", () => {
  it("挂载即刷新，默认选中全局组", async () => {
    const user = userEvent.setup();
    await renderReady(Page);

    await waitFor(() => {
      expect(refreshLexiconMock).toHaveBeenCalledOnce();
    });
    // 全局组按语言渲染 + 常驻“始终启用”；工作组（生效）用开关表示启用，不再挂徽标
    expect(screen.getByText("Global lexicon")).not.toBeNull();
    expect(screen.getByText("Always on")).not.toBeNull();
    expect(screen.getByText("工作")).not.toBeNull();
    expect(screen.queryByText("Enabled")).toBeNull();
    const workRow = screen.getByText("工作").closest("div.rounded-lg") as HTMLElement;
    expect(within(workRow).getByRole("switch")).not.toBeNull();
    // 全局组无启用开关；未生效的方言组有开关
    const globalRow = screen.getByText("Global lexicon").closest("div.rounded-lg") as HTMLElement;
    expect(within(globalRow).queryByRole("button", { name: "Enable" })).toBeNull();
    expect(within(globalRow).queryByRole("button", { name: "Disable" })).toBeNull();
    // 默认展示全局组词条
    expect(screen.getByText("权力")).not.toBeNull();
    expect(screen.queryByText("在")).toBeNull();
    expect(screen.queryByText("成长")).toBeNull();
    expect(screen.queryByText("覅")).toBeNull();
    // 切到工作组后展示其词条
    await user.click(within(workRow).getByRole("button", { name: /工作/ }));
    expect(screen.getByText("在")).not.toBeNull();
    expect(screen.getByText("成长")).not.toBeNull();
    expect(screen.queryByText("权力")).toBeNull();
  });
  it("选中全局组展示全局词条", async () => {
    const user = userEvent.setup();
    await renderReady(Page);

    const row = screen.getByText("Global lexicon").closest("div.rounded-lg") as HTMLElement;
    await user.click(within(row).getByRole("button", { name: /Global lexicon/ }));

    expect(screen.getByText("权力")).not.toBeNull();
    expect(screen.queryByText("成长")).toBeNull();
  });
  it("空词条显示空态提示", async () => {
    lexiconStateMock.value = {
      version: 1,
      groups: [globalGroup],
      entries: [],
      active_group_ids: [],
    };
    await renderReady(Page);

    expect(screen.getByText(/No entries yet/)).not.toBeNull();
  });
  it("新建分组弹窗保存调命令", async () => {
    const user = userEvent.setup();
    await renderReady(Page);

    await user.click(screen.getByRole("button", { name: "New group" }));
    const dialog = await screen.findByRole("dialog");
    expect(within(dialog).getByText("New group")).not.toBeNull();
    await user.type(within(dialog).getByLabelText("Group name"), "新分组");
    await user.click(within(dialog).getByRole("button", { name: "Save" }));

    expect(createGroupMock).toHaveBeenCalledWith("新分组");
    await waitFor(() => {
      expect(screen.queryByRole("dialog")).toBeNull();
    });
  });
  it("新建分组空名禁用保存", async () => {
    const user = userEvent.setup();
    await renderReady(Page);

    await user.click(screen.getByRole("button", { name: "New group" }));
    const dialog = await screen.findByRole("dialog");
    const save = within(dialog).getByRole("button", { name: "Save" });
    expect((save as HTMLButtonElement).disabled).toBe(true);
    await user.type(within(dialog).getByLabelText("Group name"), "   ");
    expect((save as HTMLButtonElement).disabled).toBe(true);

    await user.keyboard("{Enter}");
    expect(createGroupMock).not.toHaveBeenCalled();
  });
  it("重命名分组弹窗回填保存调命令", async () => {
    const user = userEvent.setup();
    await renderReady(Page);

    const row = screen.getByText("工作").closest("div.rounded-lg") as HTMLElement;
    await user.click(within(row).getByRole("button", { name: "More actions" }));
    await waitFor(() => {
      expect(screen.getByText("Rename")).not.toBeNull();
    });
    await user.click(screen.getByText("Rename"));
    const dialog = await screen.findByRole("dialog");
    expect(within(dialog).getByText("Rename")).not.toBeNull();
    expect((within(dialog).getByLabelText("Group name") as HTMLInputElement).value).toBe("工作");

    await user.clear(within(dialog).getByLabelText("Group name"));
    await user.type(within(dialog).getByLabelText("Group name"), "工作改名");
    await user.click(within(dialog).getByRole("button", { name: "Save" }));

    expect(renameGroupMock).toHaveBeenCalledWith("g-work", "工作改名");
    await waitFor(() => {
      expect(screen.queryByRole("dialog")).toBeNull();
    });
  });
  it("启用分组追加到生效集", async () => {
    const user = userEvent.setup();
    await renderReady(Page);

    // 方言组行内的“启用”开关
    const row = screen.getByText("方言").closest("div.rounded-lg") as HTMLElement;
    await user.click(within(row).getByRole("switch"));

    expect(setGroupsMock).toHaveBeenCalledWith("g-dialect", true);
  });
  it("禁用分组从生效集移除", async () => {
    const user = userEvent.setup();
    await renderReady(Page);

    // 工作组行内的“禁用”开关
    const row = screen.getByText("工作").closest("div.rounded-lg") as HTMLElement;
    await user.click(within(row).getByRole("switch"));

    expect(setGroupsMock).toHaveBeenCalledWith("g-work", false);
  });
  it("切换分组过滤右侧词条", async () => {
    const user = userEvent.setup();
    await renderReady(Page);

    const row = screen.getByText("方言").closest("div.rounded-lg") as HTMLElement;
    await user.click(within(row).getByRole("button", { name: /方言/ }));

    expect(screen.getByText("覅")).not.toBeNull();
    expect(screen.queryByText("成长")).toBeNull();
  });
  it("删除分组走二次确认", async () => {
    const user = userEvent.setup();
    await renderReady(Page);

    const row = screen.getByText("工作").closest("div.rounded-lg") as HTMLElement;
    await user.click(within(row).getByRole("button", { name: "More actions" }));
    await waitFor(() => {
      expect(screen.getByText("Delete group")).not.toBeNull();
    });
    await user.click(screen.getByText("Delete group"));
    const dialog = screen.getByRole("alertdialog");
    await user.click(within(dialog).getByRole("button", { name: "Delete" }));

    expect(deleteGroupMock).toHaveBeenCalledWith("g-work");
  });
  it("回车提交新建分组", async () => {
    const user = userEvent.setup();
    await renderReady(Page);

    await user.click(screen.getByRole("button", { name: "New group" }));
    const dialog = await screen.findByRole("dialog");
    await user.type(within(dialog).getByLabelText("Group name"), "新分组");
    await user.keyboard("{Enter}");

    expect(createGroupMock).toHaveBeenCalledWith("新分组");
  });
  it("选中分组行带当前位置标记", async () => {
    const user = userEvent.setup();
    await renderReady(Page);

    // 默认选中全局组
    const global = screen.getByRole("button", { name: /Global lexicon/ });
    expect(global.getAttribute("aria-current")).toBe("true");
    const inactive = screen.getByRole("button", { name: /方言/ });
    expect(inactive.hasAttribute("aria-current")).toBe(false);
    // 切到工作组后标记跟随
    await selectWorkGroup(user);
    const work = screen.getByRole("button", { name: /工作/ });
    expect(work.getAttribute("aria-current")).toBe("true");
    expect(global.hasAttribute("aria-current")).toBe(false);
  });
  it("分组更多操作含导出分组项", async () => {
    const user = userEvent.setup();
    await renderReady(Page);

    const row = screen.getByText("工作").closest("div.rounded-lg") as HTMLElement;
    await user.click(within(row).getByRole("button", { name: "More actions" }));
    await waitFor(() => {
      expect(screen.getByText("Export group")).not.toBeNull();
    });
    // 上移/下移已移入调整模式，更多菜单只留导出/删除
    expect(screen.queryByText("Move group up")).toBeNull();
    expect(screen.queryByText("Move group down")).toBeNull();
    await user.click(screen.getByText("Export group"));

    expect(exportGroupMock).toHaveBeenCalledWith("g-work");
  });
  it("底部导入按钮调导入并切组", async () => {
    const user = userEvent.setup();
    await renderReady(Page);

    await user.click(screen.getByRole("button", { name: "Import group" }));

    expect(importGroupMock).toHaveBeenCalledOnce();
  });
  it("首屏先展示加载态", () => {
    render(Page);

    expect(screen.getByText("Loading lexicon…")).not.toBeNull();
  });
  it("加载失败展示错误与重试", async () => {
    const user = userEvent.setup();
    refreshLexiconMock.mockResolvedValueOnce(false);
    render(Page);

    await waitFor(() => {
      expect(screen.getByText("Failed to load lexicon")).not.toBeNull();
    });
    await user.click(screen.getByRole("button", { name: "Retry" }));

    expect(refreshLexiconMock).toHaveBeenCalledTimes(2);
  });
});
