// 词库页组件测试：词条与编辑器。

import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { screen, waitFor, within } from "@testing-library/svelte";
import userEvent from "@testing-library/user-event";
import { m } from "#libs/i18n/paraglide/messages";
import Page from "../../../../../routes/(main)/lexicon/+page.svelte";
import {
  cleanupLexiconPage,
  createEntryMock,
  deleteEntryMock,
  installLexiconPageDomPolyfills,
  renderReady,
  resetLexiconPageEnv,
  selectWorkGroup,
  suggestPinyinMock,
  toastMocks,
  updateEntryMock,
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

describe("词库页：词条与编辑器", () => {
  it("词条编辑器显示拼音仅供参考提示", async () => {
    const user = userEvent.setup();
    await renderReady(Page);

    await user.click(screen.getByRole("button", { name: "New entry" }));
    const dialog = await screen.findByRole("dialog");
    expect(within(dialog).getByText(m.pinyin_suggestion_hint())).not.toBeNull();
  });
  it("新建词条弹窗保存调命令", async () => {
    const user = userEvent.setup();
    await renderReady(Page);

    await user.click(screen.getByRole("button", { name: "New entry" }));
    await user.type(screen.getByLabelText(/Word/), "权利");
    await user.type(screen.getByLabelText(/Pinyin/), "quan li");
    await user.click(screen.getByRole("button", { name: "Save" }));

    expect(createEntryMock).toHaveBeenCalledWith(
      expect.objectContaining({ text: "权利", pinyin: "quan li" }),
    );
  });
  it("词条开关切换调更新命令", async () => {
    const user = userEvent.setup();
    await renderReady(Page);
    await selectWorkGroup(user);

    const row = screen.getByText("成长").closest("div.rounded-lg") as HTMLElement;
    await user.click(within(row).getByRole("switch"));

    expect(updateEntryMock).toHaveBeenCalledWith("w-w2", { enabled: false }, "Entry disabled");
  });
  it("删除词条走二次确认", async () => {
    const user = userEvent.setup();
    await renderReady(Page);
    await selectWorkGroup(user);

    const row = screen.getByText("成长").closest("div.rounded-lg") as HTMLElement;
    await user.click(within(row).getByRole("button", { name: /Delete$/ }));
    const dialog = screen.getByRole("alertdialog");
    await user.click(within(dialog).getByRole("button", { name: "Delete" }));

    expect(deleteEntryMock).toHaveBeenCalledWith("w-w2");
  });
  it("新建时输入词面自动填充拼音，手改后不再覆盖", async () => {
    const user = userEvent.setup();
    await renderReady(Page);

    await user.click(screen.getByRole("button", { name: "New entry" }));
    await user.type(screen.getByLabelText(/Word/), "权力");
    const pinyinValue = (): string => (screen.getByLabelText(/Pinyin/) as HTMLInputElement).value;
    // 防抖后自动回填
    await waitFor(
      () => {
        expect(pinyinValue()).toBe("quan li");
      },
      { timeout: 3000 },
    );
    expect(suggestPinyinMock).toHaveBeenCalledWith("权力");

    // 手改拼音后锁定：再改词面不触发新的 suggest，且值保持不动
    const calls = suggestPinyinMock.mock.calls.length;
    await user.clear(screen.getByLabelText(/Pinyin/));
    await user.type(screen.getByLabelText(/Pinyin/), "ql");
    await user.type(screen.getByLabelText(/Word/), "好");
    await new Promise((resolve) => setTimeout(resolve, 600));
    expect(suggestPinyinMock.mock.calls.length).toBe(calls);
    expect(pinyinValue()).toBe("ql");
  });
  it("空拼音保存时自动填充建议", async () => {
    const user = userEvent.setup();
    await renderReady(Page);
    await selectWorkGroup(user);

    await user.click(screen.getByRole("button", { name: "New entry" }));
    await user.type(screen.getByLabelText(/Word/), "权力");
    await user.click(screen.getByRole("button", { name: "Save" }));

    expect(suggestPinyinMock).toHaveBeenCalledWith("权力");
    expect(createEntryMock).toHaveBeenCalledWith(
      expect.objectContaining({ text: "权力", pinyin: "quan li" }),
    );
  });
  it("单条新建重复词音对不落盘且弹窗保持打开", async () => {
    const user = userEvent.setup();
    await renderReady(Page);

    await user.click(screen.getByRole("button", { name: "New entry" }));
    await user.type(screen.getByLabelText(/Word/), "权力");
    // 等自动拼音回填：全局组已存在同词同音，构成重复
    await waitFor(
      () => {
        expect((screen.getByLabelText(/Pinyin/) as HTMLInputElement).value).toBe("quan li");
      },
      { timeout: 3000 },
    );
    await user.click(screen.getByRole("button", { name: "Save" }));

    expect(createEntryMock).not.toHaveBeenCalled();
    expect(toastMocks.info).toHaveBeenCalled();
    // 弹窗保持打开：保存按钮仍在
    expect(screen.getByRole("button", { name: "Save" })).not.toBeNull();
  });
});
