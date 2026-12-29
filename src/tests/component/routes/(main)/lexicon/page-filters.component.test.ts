// 词库页组件测试：排序与筛选。

import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { screen, waitFor } from "@testing-library/svelte";
import userEvent from "@testing-library/user-event";
import Page from "../../../../../routes/(main)/lexicon/+page.svelte";
import {
  cleanupLexiconPage,
  dialectGroup,
  globalGroup,
  installLexiconPageDomPolyfills,
  lexiconStateMock,
  makeEntry,
  renderReady,
  resetLexiconPageEnv,
  selectWorkGroup,
  workGroup,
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

describe("词库页：排序与筛选", () => {
  it("展示排序筛选与选择菜单入口", async () => {
    await renderReady(Page);

    expect(screen.getByRole("combobox", { name: "Sort" })).not.toBeNull();
    expect(screen.getByRole("combobox", { name: "Filter" })).not.toBeNull();
    expect(screen.getByRole("button", { name: "Selection" })).not.toBeNull();
  });
  it("筛选禁用词条并在无匹配时提示", async () => {
    const user = userEvent.setup();
    lexiconStateMock.value = {
      version: 1,
      groups: [globalGroup, workGroup, dialectGroup],
      entries: [
        makeEntry({ id: "w-w1", group_id: "g-work", text: "在", pinyin: "zai", enabled: true }),
        makeEntry({
          id: "w-w2",
          group_id: "g-work",
          text: "成长",
          pinyin: "cheng zhang",
          enabled: false,
        }),
      ],
      active_group_ids: ["g-work"],
    };
    await renderReady(Page);
    await selectWorkGroup(user);

    await user.click(screen.getByRole("combobox", { name: "Filter" }));
    await waitFor(() => {
      expect(document.querySelector('[data-value="disabled"]')).not.toBeNull();
    });
    await user.click(document.querySelector('[data-value="disabled"]') as HTMLElement);

    await waitFor(() => {
      expect(screen.queryByText("在")).toBeNull();
    });
    expect(screen.getByText("成长")).not.toBeNull();
    expect(localStorage.getItem("app.lexicon-filter")).toBe("disabled");
  });
  it("无匹配筛选显示空态提示", async () => {
    const user = userEvent.setup();
    await renderReady(Page);

    // 工作组两条均为启用，切到“未启用”即无匹配
    await user.click(screen.getByRole("combobox", { name: "Filter" }));
    await waitFor(() => {
      expect(document.querySelector('[data-value="disabled"]')).not.toBeNull();
    });
    await user.click(document.querySelector('[data-value="disabled"]') as HTMLElement);

    await waitFor(() => {
      expect(screen.getByText("No entries match the filter")).not.toBeNull();
    });
  });
  it("排序切换改顺序并持久化", async () => {
    const user = userEvent.setup();
    lexiconStateMock.value = {
      version: 1,
      groups: [globalGroup, workGroup, dialectGroup],
      entries: [
        makeEntry({ id: "w-w1", group_id: "g-work", text: "在", pinyin: "zai", weight: 0 }),
        makeEntry({
          id: "w-w2",
          group_id: "g-work",
          text: "成长",
          pinyin: "cheng zhang",
          weight: 0,
        }),
      ],
      active_group_ids: ["g-work"],
    };
    await renderReady(Page);
    await selectWorkGroup(user);

    await user.click(screen.getByRole("combobox", { name: "Sort" }));
    await waitFor(() => {
      expect(document.querySelector('[data-value="pinyin-asc"]')).not.toBeNull();
    });
    await user.click(document.querySelector('[data-value="pinyin-asc"]') as HTMLElement);

    await waitFor(() => {
      const rows = screen.getAllByRole("checkbox").map((box) => box.getAttribute("aria-label"));
      expect(rows).toEqual(["成长", "在"]);
    });
    expect(localStorage.getItem("app.lexicon-sort")).toBe("pinyin-asc");
  });
});
