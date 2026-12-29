// 指令页组件测试：编辑模式。

import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { fireEvent, screen, waitFor, within } from "@testing-library/svelte";
import userEvent from "@testing-library/user-event";
import { m } from "#libs/i18n/paraglide/messages";
import Page from "../../../../../routes/(main)/directives/+page.svelte";
import {
  cleanupDirectivePage,
  directiveStateMock,
  installDirectivePageDomPolyfills,
  makeDirective,
  renderReady,
  resetDirectivePageEnv,
  suggestMock,
  updateMock,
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

describe("指令页：编辑模式", () => {
  it("编辑模式单页展示并直接保存", async () => {
    const user = userEvent.setup();
    await renderReady(Page);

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
    await renderReady(Page);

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
    await renderReady(Page);

    const row = screen
      .getByRole("button", { name: "记事本" })
      .closest("div[role=listitem]") as HTMLElement;
    await user.click(within(row).getByRole("button", { name: "Edit" }));
    const dialog = await screen.findByRole("dialog");
    expect(within(dialog).getByText(m.pinyin_suggestion_hint())).not.toBeNull();
  });
  it("编辑模式触发文本单向联动拼音", async () => {
    const user = userEvent.setup();
    await renderReady(Page);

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
    await renderReady(Page);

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
