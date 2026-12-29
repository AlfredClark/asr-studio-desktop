// 指令页组件测试：列表与批量操作。

import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { screen, waitFor, within } from "@testing-library/svelte";
import userEvent from "@testing-library/user-event";
import Page from "../../../../../routes/(main)/directives/+page.svelte";
import {
  batchDeleteMock,
  batchEnableMock,
  cleanupDirectivePage,
  deleteMock,
  directiveStateMock,
  enableMock,
  exportMock,
  importMock,
  installDirectivePageDomPolyfills,
  moveMock,
  refreshMock,
  renderReady,
  resetDirectivePageEnv,
  waitForMenuClose,
} from "./page-fixture";

vi.mock("#libs/hooks/directives.svelte", async (importOriginal) => {
  const actual = await importOriginal<typeof import("#libs/hooks/directives.svelte")>();
  const fixture = await import("./page-fixture");
  return { ...actual, ...fixture.directiveMockOverrides };
});

vi.mock("#libs/utils/toast", async () => {
  const { toastMocks } = await import("./page-fixture");
  return { toast: toastMocks };
});

installDirectivePageDomPolyfills();

beforeEach(() => {
  resetDirectivePageEnv();
});

afterEach(() => {
  cleanupDirectivePage();
});

describe("指令页：列表与批量操作", () => {
  it("挂载拉取并渲染列表与首项详情", async () => {
    await renderReady(Page);

    expect(refreshMock).toHaveBeenCalledOnce();
    expect(screen.getAllByText("记事本").length).toBeGreaterThanOrEqual(1);
    expect(screen.getByText("计算器")).not.toBeNull();
    expect(screen.getByTestId("directive-detail")).not.toBeNull();
    // 首项自动选中：详情展示其触发文本，演示区标题与提示一并渲染
    const detail = within(screen.getByTestId("directive-detail"));
    expect(detail.getByText("打开记事本")).not.toBeNull();
    expect(detail.getByText("Effect preview")).not.toBeNull();
  });
  it("空表显示空态", async () => {
    directiveStateMock.value = [];
    await renderReady(Page);

    expect(screen.getByText("No directives yet — create one to start")).not.toBeNull();
  });
  it("点击列表项切换详情", async () => {
    const user = userEvent.setup();
    await renderReady(Page);

    await user.click(screen.getByText("计算器"));

    expect(screen.getAllByText("打开计算器").length).toBeGreaterThan(0);
  });
  it("详情常驻展示启用状态徽标", async () => {
    const user = userEvent.setup();
    await renderReady(Page);

    // 首项启用：详情展示「已启用」
    expect(within(screen.getByTestId("directive-detail")).getByText("Enabled")).not.toBeNull();

    // 次项禁用：详情展示「已禁用」，列表项本身不再出现状态徽标
    await user.click(screen.getByText("计算器"));
    expect(within(screen.getByTestId("directive-detail")).getByText("Disabled")).not.toBeNull();
    expect(screen.queryByText("Enabled")).toBeNull();
  });
  it("演示暂停后可手动步进且首尾循环", async () => {
    const user = userEvent.setup();
    await renderReady(Page);

    await user.click(screen.getByRole("button", { name: "Pause preview" }));

    // 4 个事件 + 空态共 5 态：从任意位置出发，前进 5 次必回原点
    const order = ["0 of 4", "1 of 4", "2 of 4", "3 of 4", "4 of 4"];
    const stepText = (): string => screen.getByText(/\d of 4/).textContent ?? "";
    const start = stepText();
    expect(order).toContain(start);
    const forward = screen.getByRole("button", { name: "Step forward" });
    for (let i = 0; i < 5; i += 1) await user.click(forward);
    expect(stepText()).toBe(start);
    // 再进一步：走到循环下一态
    await user.click(forward);
    expect(stepText()).toBe(order[(order.indexOf(start) + 1) % order.length]);

    // 后退同样回绕：回到起点
    const back = screen.getByRole("button", { name: "Step back" });
    await user.click(back);
    expect(stepText()).toBe(start);
  });
  it("正常模式无排序入口，调整模式上下移透传并禁用首尾边界", async () => {
    const user = userEvent.setup();
    await renderReady(Page);

    // 正常模式：排序入口与复选框均不出现
    expect(screen.queryByRole("button", { name: "Move directive up" })).toBeNull();
    expect(screen.queryByRole("button", { name: "Move directive down" })).toBeNull();
    expect(screen.queryByRole("checkbox")).toBeNull();

    await user.click(screen.getByRole("button", { name: "Adjust list" }));

    const upButtons = screen.getAllByRole("button", { name: "Move directive up" });
    const downButtons = screen.getAllByRole("button", { name: "Move directive down" });
    // 首行不可上移，末行不可下移
    expect((upButtons[0] as HTMLButtonElement).disabled).toBe(true);
    expect((downButtons[downButtons.length - 1] as HTMLButtonElement).disabled).toBe(true);

    await user.click(downButtons[0]);
    expect(moveMock).toHaveBeenCalledWith("d-1", "down");

    // 移动请求结算后所有移动按钮禁用，结算后恢复
    await waitFor(() => expect((upButtons[1] as HTMLButtonElement).disabled).toBe(false));
    await user.click(upButtons[1]);
    expect(moveMock).toHaveBeenCalledWith("d-2", "up");
  });
  it("调整模式切换显隐并禁用详情编辑", async () => {
    const user = userEvent.setup();
    await renderReady(Page);

    await user.click(screen.getByRole("button", { name: "Adjust list" }));

    // 新建按钮收起，替换为全选复选框 + 完成按钮；无勾选时批量按钮不出现
    expect(screen.queryByRole("button", { name: "New directive" })).toBeNull();
    expect(screen.getByRole("checkbox", { name: "Select all" })).not.toBeNull();
    expect(screen.getByRole("button", { name: "Done" })).not.toBeNull();
    expect(screen.queryByRole("button", { name: "Batch actions" })).toBeNull();
    // 行内开关与单行编辑/删除收起，行首复选框出现
    expect(screen.queryByRole("switch")).toBeNull();
    expect(screen.getAllByRole("checkbox").length).toBe(3);
    // 右侧详情编辑禁用
    const detail = within(screen.getByTestId("directive-detail"));
    expect((detail.getByRole("button", { name: "Edit" }) as HTMLButtonElement).disabled).toBe(true);

    await user.click(screen.getByRole("button", { name: "Done" }));

    // 退出后恢复正常模式
    expect(screen.getByRole("button", { name: "New directive" })).not.toBeNull();
    expect(screen.queryByRole("checkbox")).toBeNull();
    expect(screen.getAllByRole("switch").length).toBeGreaterThan(0);
  });
  it("全选三态与批量启用透传", async () => {
    const user = userEvent.setup();
    await renderReady(Page);

    await user.click(screen.getByRole("button", { name: "Adjust list" }));
    const selectAll = screen.getByRole("checkbox", { name: "Select all" });
    expect(screen.getByText("0 selected")).not.toBeNull();

    // 单勾一行：计数更新，批量按钮出现
    await user.click(screen.getByRole("checkbox", { name: "记事本" }));
    expect(screen.getByText("1 selected")).not.toBeNull();
    await user.click(screen.getByRole("button", { name: "Batch actions" }));
    await waitFor(() => {
      expect(screen.getByText("Enable selected")).not.toBeNull();
    });
    await user.click(screen.getByText("Enable selected"));
    expect(batchEnableMock).toHaveBeenCalledWith(["d-1"], true);
    await waitForMenuClose();

    // 全选：两行全勾
    await user.click(selectAll);
    expect(screen.getByText("2 selected")).not.toBeNull();
    // 再点全选：清空
    await user.click(selectAll);
    expect(screen.getByText("0 selected")).not.toBeNull();
    expect(screen.queryByRole("button", { name: "Batch actions" })).toBeNull();
  });
  it("批量导出透传勾选 id 并留在调整模式", async () => {
    const user = userEvent.setup();
    await renderReady(Page);

    await user.click(screen.getByRole("button", { name: "Adjust list" }));
    await user.click(screen.getByRole("checkbox", { name: "记事本" }));
    await user.click(screen.getByRole("button", { name: "Batch actions" }));
    await waitFor(() => {
      expect(screen.getByText("Export selected")).not.toBeNull();
    });
    await user.click(screen.getByText("Export selected"));

    expect(exportMock).toHaveBeenCalledWith(["d-1"]);
    expect(screen.getByRole("button", { name: "Done" })).not.toBeNull();
  });
  it("导入成功后选中首条", async () => {
    const user = userEvent.setup();
    importMock.mockResolvedValueOnce("d-2");
    await renderReady(Page);

    await user.click(screen.getByRole("button", { name: "Import directives" }));

    expect(importMock).toHaveBeenCalledOnce();
    const detail = within(screen.getByTestId("directive-detail"));
    expect(detail.getByText("打开计算器")).not.toBeNull();
  });
  it("批量删除走二次确认并透传勾选 id", async () => {
    const user = userEvent.setup();
    await renderReady(Page);

    await user.click(screen.getByRole("button", { name: "Adjust list" }));
    await user.click(screen.getByRole("checkbox", { name: "Select all" }));
    await user.click(screen.getByRole("button", { name: "Batch actions" }));
    await waitFor(() => {
      expect(screen.getByText("Delete selected")).not.toBeNull();
    });
    await user.click(screen.getByText("Delete selected"));

    const dialog = screen.getByRole("alertdialog");
    expect(within(dialog).getByText("Delete 2 directives?")).not.toBeNull();
    await user.click(within(dialog).getByRole("button", { name: "Delete" }));

    expect(batchDeleteMock).toHaveBeenCalledWith(["d-1", "d-2"]);
  });
  it("启用切换透传", async () => {
    const user = userEvent.setup();
    await renderReady(Page);

    const toggles = screen.getAllByRole("switch", { name: "Disable" });
    await user.click(toggles[0]);

    expect(enableMock).toHaveBeenCalledWith("d-1", false);
  });
  it("删除走二次确认并传 id", async () => {
    const user = userEvent.setup();
    await renderReady(Page);

    const deletes = screen.getAllByRole("button", { name: "Delete" });
    await user.click(deletes[0]);

    const dialog = screen.getByRole("alertdialog");
    expect(dialog).not.toBeNull();
    await user.click(within(dialog).getByRole("button", { name: "Delete" }));

    expect(deleteMock).toHaveBeenCalledWith("d-1");
  });
});
