// 指令页组件测试：新建向导与录制。

import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { fireEvent, screen, waitFor, within } from "@testing-library/svelte";
import userEvent from "@testing-library/user-event";
import Page from "../../../../../routes/(main)/directives/+page.svelte";
import {
  cleanupDirectivePage,
  createMock,
  gotoKeysStep,
  installDirectivePageDomPolyfills,
  renderReady,
  resetDirectivePageEnv,
  suggestMock,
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

describe("指令页：新建向导与录制", () => {
  it("第一步空字段下一步拦截并内联报错", async () => {
    const user = userEvent.setup();
    await renderReady(Page);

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
    await renderReady(Page);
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
    await renderReady(Page);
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
    await renderReady(Page);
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
    await renderReady(Page);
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
    await renderReady(Page);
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
    await renderReady(Page);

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
    await renderReady(Page);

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
    await renderReady(Page);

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
    await renderReady(Page);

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
    await renderReady(Page);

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
    await renderReady(Page);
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
    await renderReady(Page);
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
});
