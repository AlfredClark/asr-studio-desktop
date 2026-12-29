import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { cleanup, fireEvent, render, screen, waitFor, within } from "@testing-library/svelte";
import userEvent from "@testing-library/user-event";
import type { Directive } from "#libs/commands/types";
import { m } from "#libs/i18n/paraglide/messages";
import Page from "../../../../../routes/(main)/directives/+page.svelte";

// bits-ui 组件在 jsdom 下缺失的浏览器 API，就地补齐（同词库页测试）。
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

// 纯替身：指令 hook 全部 mock，只验证指令页的组装——
// 列表、详情切换、启用、删除确认、新建弹窗的录制接线。
// 纯函数（isTriggerDuplicate / areActionsBalanced）保留实现，其余行为全部 mock。
const refreshMock = vi.hoisted(() => vi.fn());
const createMock = vi.hoisted(() => vi.fn());
const updateMock = vi.hoisted(() => vi.fn());
const deleteMock = vi.hoisted(() => vi.fn());
const moveMock = vi.hoisted(() => vi.fn());
const enableMock = vi.hoisted(() => vi.fn());
const batchEnableMock = vi.hoisted(() => vi.fn());
const batchDeleteMock = vi.hoisted(() => vi.fn());
const exportMock = vi.hoisted(() => vi.fn());
const importMock = vi.hoisted(() => vi.fn());
const suggestMock = vi.hoisted(() => vi.fn());
const toastMocks = vi.hoisted(() => ({ success: vi.fn(), error: vi.fn(), info: vi.fn() }));
const directiveStateMock = vi.hoisted((): { value: Directive[] } => ({ value: [] }));

function makeDirective(partial: Partial<Directive> & { id: string }): Directive {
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

vi.mock("#libs/hooks/directives.svelte", async (importOriginal) => {
  const actual = await importOriginal<typeof import("#libs/hooks/directives.svelte")>();
  return {
    ...actual,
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
});

vi.mock("#libs/utils/toast", () => ({ toast: toastMocks }));

beforeEach(() => {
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
});

afterEach(() => {
  cleanup();
  document.body.removeAttribute("style");
});

/** 渲染并等到首次水合完成（加载门控消退） */
async function renderReady(): Promise<void> {
  render(Page);
  await waitFor(() => {
    expect(screen.queryByText("Loading directives…")).toBeNull();
  });
}

/** 等下拉菜单完全关闭：bits-ui 菜单打开时锁 body 的 pointer-events，退出动画结束才释放 */
async function waitForMenuClose(): Promise<void> {
  await waitFor(() => {
    expect(document.body.style.pointerEvents).not.toBe("none");
  });
}

describe("指令页", () => {
  it("挂载拉取并渲染列表与首项详情", async () => {
    await renderReady();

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
    await renderReady();

    expect(screen.getByText("No directives yet — create one to start")).not.toBeNull();
  });

  it("点击列表项切换详情", async () => {
    const user = userEvent.setup();
    await renderReady();

    await user.click(screen.getByText("计算器"));

    expect(screen.getAllByText("打开计算器").length).toBeGreaterThan(0);
  });

  it("详情常驻展示启用状态徽标", async () => {
    const user = userEvent.setup();
    await renderReady();

    // 首项启用：详情展示「已启用」
    expect(within(screen.getByTestId("directive-detail")).getByText("Enabled")).not.toBeNull();

    // 次项禁用：详情展示「已禁用」，列表项本身不再出现状态徽标
    await user.click(screen.getByText("计算器"));
    expect(within(screen.getByTestId("directive-detail")).getByText("Disabled")).not.toBeNull();
    expect(screen.queryByText("Enabled")).toBeNull();
  });

  it("演示暂停后可手动步进且首尾循环", async () => {
    const user = userEvent.setup();
    await renderReady();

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
    await renderReady();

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
    await renderReady();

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
    await renderReady();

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
    await renderReady();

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
    await renderReady();

    await user.click(screen.getByRole("button", { name: "Import directives" }));

    expect(importMock).toHaveBeenCalledOnce();
    const detail = within(screen.getByTestId("directive-detail"));
    expect(detail.getByText("打开计算器")).not.toBeNull();
  });

  it("批量删除走二次确认并透传勾选 id", async () => {
    const user = userEvent.setup();
    await renderReady();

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
    await renderReady();

    const toggles = screen.getAllByRole("switch", { name: "Disable" });
    await user.click(toggles[0]);

    expect(enableMock).toHaveBeenCalledWith("d-1", false);
  });

  it("删除走二次确认并传 id", async () => {
    const user = userEvent.setup();
    await renderReady();

    const deletes = screen.getAllByRole("button", { name: "Delete" });
    await user.click(deletes[0]);

    const dialog = screen.getByRole("alertdialog");
    expect(dialog).not.toBeNull();
    await user.click(within(dialog).getByRole("button", { name: "Delete" }));

    expect(deleteMock).toHaveBeenCalledWith("d-1");
  });

  /** 新建弹窗走到按键步：填触发词后下一步 */
  async function gotoKeysStep(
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

  it("编辑模式单页展示并直接保存", async () => {
    const user = userEvent.setup();
    await renderReady();

    const row = screen
      .getByRole("button", { name: "记事本" })
      .closest("div[role=listitem]") as HTMLElement;
    await user.click(within(row).getByRole("button", { name: "Edit" }));
    const dialog = await screen.findByRole("dialog");
    const scope = within(dialog);

    // 两块同屏：触发输入、按键录制；回顾演示块编辑模式不拼接
    expect(scope.getByLabelText("Name")).not.toBeNull();
    expect(scope.getByRole("button", { name: "Hold to record" })).not.toBeNull();
    expect(scope.queryByText("Effect preview")).toBeNull();
    expect(scope.queryByRole("button", { name: "Next" })).toBeNull();

    await user.clear(scope.getByLabelText("Name"));
    await user.type(scope.getByLabelText("Name"), "记事本改名");
    await user.click(scope.getByRole("button", { name: "Save" }));

    expect(updateMock).toHaveBeenCalledWith("d-1", expect.objectContaining({ name: "记事本改名" }));
    await waitFor(() => {
      expect(screen.queryByRole("dialog")).toBeNull();
    });
  });

  it("编辑模式清空按键后保存被拦截", async () => {
    const user = userEvent.setup();
    await renderReady();

    const row = screen
      .getByRole("button", { name: "记事本" })
      .closest("div[role=listitem]") as HTMLElement;
    await user.click(within(row).getByRole("button", { name: "Edit" }));
    const dialog = await screen.findByRole("dialog");
    const scope = within(dialog);

    await user.click(scope.getByRole("button", { name: "Clear sequence" }));
    await user.click(scope.getByRole("button", { name: "Save" }));

    await waitFor(() => {
      const error = dialog.querySelector("span.font-normal.text-destructive");
      expect(error?.textContent).toContain("Record at least one key event");
    });
    expect(updateMock).not.toHaveBeenCalled();
  });

  it("指令编辑器显示拼音仅供参考提示", async () => {
    const user = userEvent.setup();
    await renderReady();

    const row = screen
      .getByRole("button", { name: "记事本" })
      .closest("div[role=listitem]") as HTMLElement;
    await user.click(within(row).getByRole("button", { name: "Edit" }));
    const dialog = await screen.findByRole("dialog");
    expect(within(dialog).getByText(m.pinyin_suggestion_hint())).not.toBeNull();
  });

  it("编辑模式触发文本单向联动拼音", async () => {
    const user = userEvent.setup();
    await renderReady();

    const row = screen
      .getByRole("button", { name: "记事本" })
      .closest("div[role=listitem]") as HTMLElement;
    await user.click(within(row).getByRole("button", { name: "Edit" }));
    const dialog = await screen.findByRole("dialog");
    const scope = within(dialog);
    const triggerInput = scope.getByLabelText("Trigger text") as HTMLInputElement;
    const pinyinInput = scope.getByLabelText(/Trigger pinyin/) as HTMLInputElement;

    // 打开时不覆盖存量拼音
    expect(pinyinInput.value).toBe("da kai ji shi ben");
    expect(suggestMock).not.toHaveBeenCalled();

    // 改触发文本 → 自动联动拼音
    await user.clear(triggerInput);
    await user.type(triggerInput, "打开计算器");
    await waitFor(() => {
      expect(pinyinInput.value).toBe("fu zhi");
    });
    expect(suggestMock).toHaveBeenCalledWith("打开计算器");

    // 改拼音不反向影响触发文本，且锁定后不再联动
    await user.clear(pinyinInput);
    await user.type(pinyinInput, "shou dong");
    expect(triggerInput.value).toBe("打开计算器");
    await user.type(triggerInput, "X");
    expect(pinyinInput.value).toBe("shou dong");

    // 重新生成刷新拼音
    await user.click(scope.getByRole("button", { name: "Regenerate" }));
    await waitFor(() => {
      expect(pinyinInput.value).toBe("fu zhi");
    });
    expect(suggestMock).toHaveBeenCalledWith("打开计算器X");
  });

  it("第一步空字段下一步拦截并内联报错", async () => {
    const user = userEvent.setup();
    await renderReady();

    await user.click(screen.getByRole("button", { name: "New directive" }));
    await waitFor(() => {
      expect(screen.getByRole("button", { name: "Next" })).not.toBeNull();
    });
    await user.click(screen.getByRole("button", { name: "Next" }));

    expect(screen.getByText("Name is required")).not.toBeNull();
    expect(screen.getByText("Trigger text is required")).not.toBeNull();
    // 未进入按键步
    expect(screen.queryByText("Action sequence (0)")).toBeNull();
  });

  it("按住模式 mousedown 按下 mouseup 松开", async () => {
    const user = userEvent.setup();
    await renderReady();
    const dialogScope = await gotoKeysStep(user);

    const ctrl = dialogScope.getAllByRole("button", { name: "Ctrl" })[0];
    expect(ctrl.getAttribute("aria-pressed")).toBe("false");
    fireEvent.mouseDown(ctrl);
    expect(ctrl.getAttribute("aria-pressed")).toBe("true");
    expect(dialogScope.getByText("1. Ctrl ↓")).not.toBeNull();
    fireEvent.mouseUp(ctrl);
    expect(ctrl.getAttribute("aria-pressed")).toBe("false");
    expect(dialogScope.getByText("2. Ctrl ↑")).not.toBeNull();
  });

  it("点按模式交替按下松开并清空复位", async () => {
    const user = userEvent.setup();
    await renderReady();
    const dialogScope = await gotoKeysStep(user);

    await user.click(dialogScope.getByRole("button", { name: "Tap to toggle" }));

    const ctrl = dialogScope.getAllByRole("button", { name: "Ctrl" })[0];
    expect(ctrl.getAttribute("aria-pressed")).toBe("false");
    await user.click(ctrl);
    expect(ctrl.getAttribute("aria-pressed")).toBe("true");
    expect(dialogScope.getByText("1. Ctrl ↓")).not.toBeNull();

    await user.click(dialogScope.getByRole("button", { name: "C" }));
    expect(dialogScope.getByText("2. C ↓")).not.toBeNull();

    await user.click(dialogScope.getByRole("button", { name: "Clear sequence" }));
    expect(dialogScope.queryByText("1. Ctrl ↓")).toBeNull();
    expect(ctrl.getAttribute("aria-pressed")).toBe("false");
  });

  it("单颗事件可独立移除", async () => {
    const user = userEvent.setup();
    await renderReady();
    const dialogScope = await gotoKeysStep(user);

    await user.click(dialogScope.getByRole("button", { name: "Tap to toggle" }));
    await user.click(dialogScope.getAllByRole("button", { name: "Ctrl" })[0]);
    await user.click(dialogScope.getByRole("button", { name: "C" }));
    expect(dialogScope.getByText("2. C ↓")).not.toBeNull();

    await user.click(dialogScope.getAllByRole("button", { name: "Remove this event" })[0]);
    expect(dialogScope.queryByText("1. Ctrl ↓")).toBeNull();
    expect(dialogScope.getByText("1. C ↓")).not.toBeNull();
  });

  it("未闭合时自动闭合按钮按序补松开", async () => {
    const user = userEvent.setup();
    await renderReady();
    const dialogScope = await gotoKeysStep(user);

    // 空序列不展示自动闭合
    expect(dialogScope.queryByRole("button", { name: "Auto release" })).toBeNull();

    // 切点按模式录 Ctrl + C：两键按住未放
    await user.click(dialogScope.getByRole("button", { name: "Tap to toggle" }));
    await user.click(dialogScope.getAllByRole("button", { name: "Ctrl" })[0]);
    await user.click(dialogScope.getByRole("button", { name: "C" }));
    expect(dialogScope.getByText("2. C ↓")).not.toBeNull();

    await user.click(dialogScope.getByRole("button", { name: "Auto release" }));
    // 按按下顺序补松开：先 Ctrl 后 C
    expect(dialogScope.getByText("3. Ctrl ↑")).not.toBeNull();
    expect(dialogScope.getByText("4. C ↑")).not.toBeNull();
    // 闭合后按钮收起
    expect(dialogScope.queryByRole("button", { name: "Auto release" })).toBeNull();
  });

  it("保存新建透传全部字段", async () => {
    const user = userEvent.setup();
    await renderReady();
    const dialogScope = await gotoKeysStep(user);

    // 点按模式录一对按放，经确认步保存
    await user.click(dialogScope.getByRole("button", { name: "Tap to toggle" }));
    const ctrls = dialogScope.getAllByRole("button", { name: "Ctrl" });
    await user.click(ctrls[0]);
    await user.click(ctrls[0]);
    await user.click(dialogScope.getByRole("button", { name: "Next" }));
    await waitFor(() => {
      expect(dialogScope.getByRole("button", { name: "Save" })).not.toBeNull();
    });
    await user.click(dialogScope.getByRole("button", { name: "Save" }));

    expect(createMock).toHaveBeenCalledWith(
      expect.objectContaining({
        name: "复制",
        triggerText: "复制",
        tolerance: 0,
        actions: [
          { key: "LControl", direction: "press" },
          { key: "LControl", direction: "release" },
        ],
      }),
    );
  });

  it("打开容错开关后保存透传容错值", async () => {
    const user = userEvent.setup();
    await renderReady();

    await user.click(screen.getByRole("button", { name: "New directive" }));
    await waitFor(() => {
      expect(screen.getByRole("button", { name: "Next" })).not.toBeNull();
    });
    const dialog = screen.getByRole("dialog");
    const dialogScope = within(dialog);
    await user.type(dialogScope.getByLabelText("Name"), "容错");
    await user.type(dialogScope.getByLabelText("Trigger text"), "打开发射台");
    // 第一步两个开关：启用与拼音容错，打开第二个
    await user.click(dialogScope.getAllByRole("switch")[1]);
    await user.click(dialogScope.getByRole("button", { name: "Next" }));
    await waitFor(() => {
      expect(dialogScope.getByText("Action sequence (0)")).not.toBeNull();
    });

    await user.click(dialogScope.getByRole("button", { name: "Tap to toggle" }));
    const ctrls = dialogScope.getAllByRole("button", { name: "Ctrl" });
    await user.click(ctrls[0]);
    await user.click(ctrls[0]);
    await user.click(dialogScope.getByRole("button", { name: "Next" }));
    await waitFor(() => {
      expect(dialogScope.getByRole("button", { name: "Save" })).not.toBeNull();
    });
    await user.click(dialogScope.getByRole("button", { name: "Save" }));

    expect(createMock).toHaveBeenCalledWith(
      expect.objectContaining({ triggerText: "打开发射台", tolerance: 1 }),
    );
  });

  it("触发文本重复时拦截保存", async () => {
    const user = userEvent.setup();
    await renderReady();

    await user.click(screen.getByRole("button", { name: "New directive" }));
    await waitFor(() => {
      expect(screen.getByRole("button", { name: "Next" })).not.toBeNull();
    });
    const dialog = screen.getByRole("dialog");
    await user.type(within(dialog).getByLabelText("Name"), "重复");
    await user.type(within(dialog).getByLabelText("Trigger text"), "打开记事本");
    await user.click(within(dialog).getByRole("button", { name: "Next" }));

    // 内联判重，未进入按键步
    await waitFor(() => {
      expect(within(dialog).getByText("This trigger text already exists")).not.toBeNull();
    });
    expect(within(dialog).queryByText("Action sequence (0)")).toBeNull();
    expect(createMock).not.toHaveBeenCalled();
  });

  it("触发拼音重复时拦截保存", async () => {
    const user = userEvent.setup();
    suggestMock.mockResolvedValue("da kai ji shi ben");
    await renderReady();

    await user.click(screen.getByRole("button", { name: "New directive" }));
    await waitFor(() => {
      expect(screen.getByRole("button", { name: "Next" })).not.toBeNull();
    });
    const dialog = screen.getByRole("dialog");
    await user.type(within(dialog).getByLabelText("Name"), "重复拼音");
    await user.type(within(dialog).getByLabelText("Trigger text"), "全新词");
    await user.click(within(dialog).getByRole("button", { name: "Next" }));

    await waitFor(() => {
      expect(within(dialog).getByText("This trigger text already exists")).not.toBeNull();
    });
    expect(createMock).not.toHaveBeenCalled();
  });

  it("触发文本去标点后重复时拦截保存", async () => {
    const user = userEvent.setup();
    await renderReady();

    await user.click(screen.getByRole("button", { name: "New directive" }));
    await waitFor(() => {
      expect(screen.getByRole("button", { name: "Next" })).not.toBeNull();
    });
    const dialog = screen.getByRole("dialog");
    await user.type(within(dialog).getByLabelText("Name"), "标点变体");
    await user.type(within(dialog).getByLabelText("Trigger text"), "打开，记事本。");
    await user.click(within(dialog).getByRole("button", { name: "Next" }));

    // 与存量「打开记事本」去标点后相同，拦截且不进入按键步
    await waitFor(() => {
      expect(within(dialog).getByText("This trigger text already exists")).not.toBeNull();
    });
    expect(within(dialog).queryByText("Action sequence (0)")).toBeNull();
    expect(createMock).not.toHaveBeenCalled();
  });

  it("纯标点触发词按空输入拦截", async () => {
    const user = userEvent.setup();
    await renderReady();

    await user.click(screen.getByRole("button", { name: "New directive" }));
    await waitFor(() => {
      expect(screen.getByRole("button", { name: "Next" })).not.toBeNull();
    });
    const dialog = screen.getByRole("dialog");
    await user.type(within(dialog).getByLabelText("Name"), "纯标点");
    await user.type(within(dialog).getByLabelText("Trigger text"), "，。！");
    await user.click(within(dialog).getByRole("button", { name: "Next" }));

    await waitFor(() => {
      expect(within(dialog).getByText("Trigger text is required")).not.toBeNull();
    });
    expect(within(dialog).queryByText("Action sequence (0)")).toBeNull();
    expect(createMock).not.toHaveBeenCalled();
  });

  it("第二步切换插入文本并原样保存多行内容", async () => {
    const user = userEvent.setup();
    await renderReady();
    const dialogScope = await gotoKeysStep(user);

    await user.click(dialogScope.getByRole("button", { name: "Insert text" }));
    expect(dialogScope.queryByRole("button", { name: "Hold to record" })).toBeNull();
    const textarea = dialogScope.getByLabelText("Text to insert") as HTMLTextAreaElement;

    // 纯空白拦截并停留第二步
    await user.click(dialogScope.getByRole("button", { name: "Next" }));
    await waitFor(() => {
      expect(dialogScope.getByText("Text to insert is required")).not.toBeNull();
    });
    expect(dialogScope.queryByRole("button", { name: "Save" })).toBeNull();

    const multiline = "Line 1\n\nLine 2  ";
    await fireEvent.input(textarea, { target: { value: multiline } });
    expect(dialogScope.queryByText("Text to insert is required")).toBeNull();
    await user.click(dialogScope.getByRole("button", { name: "Next" }));
    await waitFor(() => {
      expect(dialogScope.getByRole("button", { name: "Save" })).not.toBeNull();
    });
    expect(dialogScope.getByText("Inserted text")).not.toBeNull();
    expect(dialogScope.queryByText("Effect preview")).toBeNull();
    expect(screen.getByRole("dialog").querySelector("pre")?.textContent).toBe(multiline);
    await user.click(dialogScope.getByRole("button", { name: "Save" }));

    expect(createMock).toHaveBeenCalledWith(
      expect.objectContaining({ actions: [], insertText: multiline }),
    );
  });

  it("第二步切换操作类型保留两边草稿", async () => {
    const user = userEvent.setup();
    await renderReady();
    const dialogScope = await gotoKeysStep(user);

    await user.click(dialogScope.getByRole("button", { name: "Tap to toggle" }));
    await user.click(dialogScope.getAllByRole("button", { name: "Ctrl" })[0]);
    expect(dialogScope.getByText("1. Ctrl ↓")).not.toBeNull();

    await user.click(dialogScope.getByRole("button", { name: "Insert text" }));
    const textarea = dialogScope.getByLabelText("Text to insert") as HTMLTextAreaElement;
    await fireEvent.input(textarea, { target: { value: "保留文本\n" } });

    await user.click(dialogScope.getByRole("button", { name: "Key sequence" }));
    expect(dialogScope.getByText("1. Ctrl ↓")).not.toBeNull();
    await user.click(dialogScope.getByRole("button", { name: "Insert text" }));
    expect((dialogScope.getByLabelText("Text to insert") as HTMLTextAreaElement).value).toBe(
      "保留文本\n",
    );
  });

  it("文本指令详情隐藏键盘演示且编辑回填多行文本", async () => {
    const user = userEvent.setup();
    const multiline = "第一行\n\n第二行  ";
    directiveStateMock.value = [
      makeDirective({
        id: "d-3",
        name: "签名",
        trigger_text: "插入签名",
        trigger_pinyin: "cha ru qian ming",
        actions: [],
        insert_text: multiline,
      }),
    ];
    await renderReady();

    const detail = within(screen.getByTestId("directive-detail"));
    expect(detail.getByText("Insert text")).not.toBeNull();
    expect(detail.getByText("Inserted text")).not.toBeNull();
    expect(detail.queryByText("Effect preview")).toBeNull();
    expect(screen.getByTestId("directive-detail").querySelector("pre")?.textContent).toBe(
      multiline,
    );

    await user.click(detail.getByRole("button", { name: "Edit" }));
    const dialog = await screen.findByRole("dialog");
    const scope = within(dialog);
    const textarea = scope.getByLabelText("Text to insert") as HTMLTextAreaElement;
    expect(textarea.value).toBe(multiline);
    expect(scope.getByRole("button", { name: "Key sequence" }).getAttribute("aria-pressed")).toBe(
      "false",
    );

    await fireEvent.input(textarea, { target: { value: "新第一行\n新第二行" } });
    await user.click(scope.getByRole("button", { name: "Save" }));

    expect(updateMock).toHaveBeenCalledWith(
      "d-3",
      expect.objectContaining({ actions: [], insertText: "新第一行\n新第二行" }),
    );
  });
});
