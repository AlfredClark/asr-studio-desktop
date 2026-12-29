import { afterEach, describe, expect, it } from "vitest";
import { cleanup, render, screen } from "@testing-library/svelte";
import Component from "../../../../components/common/recording-indicator-pill.svelte";

afterEach(() => {
  cleanup();
});

describe("录音指示胶囊", () => {
  it("录音态显示文案与 9 柱流动菱形波形", () => {
    const { container } = render(Component, {
      props: { activity: "recording", level: 0.5 },
    });

    expect(screen.getByText("Listening…")).not.toBeNull();
    expect(container.querySelectorAll("[data-recognizing-dot]").length).toBe(0);
    const bars = Array.from(container.querySelectorAll<HTMLElement>("[data-wave-bar]"));
    expect(bars.length).toBe(9);
    for (const bar of bars) {
      const height = Number.parseFloat(bar.style.height);
      expect(Number.isInteger(height)).toBe(true);
      expect(height).toBeGreaterThanOrEqual(Math.round(2.5));
      expect(height).toBeLessThanOrEqual(22);
      expect(Number.parseFloat(bar.style.opacity)).toBeGreaterThan(0);
    }
  });

  it("音量越大波形柱整体越高", () => {
    const silent = render(Component, {
      props: { activity: "recording", level: 0 },
    });
    const silentHeights = Array.from(
      silent.container.querySelectorAll<HTMLElement>("[data-wave-bar]"),
    ).map((bar) => Number.parseFloat(bar.style.height));
    cleanup();

    const loud = render(Component, {
      props: { activity: "recording", level: 1 },
    });
    const loudHeights = Array.from(
      loud.container.querySelectorAll<HTMLElement>("[data-wave-bar]"),
    ).map((bar) => Number.parseFloat(bar.style.height));
    const sum = (values: number[]): number => values.reduce((total, value) => total + value, 0);

    expect(sum(loudHeights)).toBeGreaterThan(sum(silentHeights));
  });

  it("异常电平值被夹紧，不产生非法高度", () => {
    const { container } = render(Component, {
      props: { activity: "recording", level: Number.NaN },
    });

    const heights = Array.from(container.querySelectorAll<HTMLElement>("[data-wave-bar]")).map(
      (bar) => bar.style.height,
    );
    expect(heights.every((height) => !height.includes("NaN"))).toBe(true);
  });

  it("识别态显示文案、旋转指示与三点错峰明灭动画，不渲染电平波形", () => {
    const { container } = render(Component, {
      props: { activity: "recognizing", level: 1 },
    });

    expect(screen.getByText("Recognizing text…")).not.toBeNull();
    expect(container.querySelectorAll("[data-wave-bar]").length).toBe(0);
    const dots = Array.from(container.querySelectorAll<HTMLElement>("[data-recognizing-dot]"));
    expect(dots.length).toBe(3);
    expect(dots.map((dot) => dot.style.animationDelay)).toEqual(["0ms", "160ms", "320ms"]);
    for (const dot of dots) {
      expect(dot.className).toContain("motion-safe:animate-hud-dot-pulse");
      expect(dot.className).toContain("opacity-45");
    }
    expect(container.textContent).not.toContain("•••");
  });

  it("识别态按触发场景显示指令识别文案", () => {
    render(Component, {
      props: { activity: "recognizing", recognizingKind: "directive" },
    });

    expect(screen.getByText("Recognizing directive…")).not.toBeNull();
  });

  it("指令执行态显示执行文案，不渲染波形与识别动画", () => {
    const { container } = render(Component, {
      props: { activity: "executing_directive" },
    });

    expect(screen.getByText("Executing directive…")).not.toBeNull();
    expect(container.querySelectorAll("[data-wave-bar]").length).toBe(0);
    expect(container.querySelectorAll("[data-recognizing-dot]").length).toBe(0);
  });

  it("通知态显示收录结果文案，不渲染波形与识别动画", () => {
    const { container } = render(Component, {
      props: {
        activity: "notice",
        notice: { kind: "quick_lexicon", text: "成长、权力" },
      },
    });

    expect(screen.getByText("Collected: 成长、权力")).not.toBeNull();
    expect(container.querySelectorAll("[data-wave-bar]").length).toBe(0);
    expect(container.querySelectorAll("[data-recognizing-dot]").length).toBe(0);
  });

  it("指令通知态显示指令执行文案", () => {
    render(Component, {
      props: {
        activity: "notice",
        notice: { kind: "directive", text: "打开记事本" },
      },
    });

    expect(screen.getByText("Executed: 打开记事本")).not.toBeNull();
  });

  it("指令未命中通知显示实际识别文本并使用非勾选图标", () => {
    const { container } = render(Component, {
      props: {
        activity: "notice",
        notice: { kind: "directive_missed", text: "打开文件" },
      },
    });

    expect(screen.getByText("No matching directive: 打开文件")).not.toBeNull();
    expect(container.querySelector('[data-notice-icon="missed"]')).not.toBeNull();
    expect(container.querySelector('[data-notice-icon="check"]')).toBeNull();
  });

  it("指令未命中通知无识别文本时回落通用文案", () => {
    render(Component, {
      props: {
        activity: "notice",
        notice: { kind: "directive_missed", text: "" },
      },
    });

    expect(screen.getByText("No matching directive")).not.toBeNull();
  });

  it("浮窗配色、不透明度与圆角形态按设置渲染", () => {
    render(Component, {
      props: {
        activity: "recording",
        accent: "amber",
        opacity: 80,
        shape: "rounded",
      },
    });

    const root = screen.getByRole("status");
    expect(root.getAttribute("data-hud-accent")).toBe("amber");
    expect(root.getAttribute("style")).toContain("--hud-opacity: 80%");
    expect(root.className).toContain("rounded-[12px]");
    expect(root.className).not.toContain("rounded-full");
  });

  it("浮窗主题与描边开关按设置渲染", () => {
    render(Component, {
      props: {
        activity: "recording",
        theme: "light",
        border: false,
      },
    });

    const root = screen.getByRole("status");
    expect(root.getAttribute("data-hud-theme")).toBe("light");
    expect(root.classList.contains("border")).toBe(false);
    expect(root.className).not.toContain("border-hud-border");
  });

  it("直角形态不输出圆角类", () => {
    render(Component, {
      props: { activity: "recording", shape: "square" },
    });

    const root = screen.getByRole("status");
    expect(root.className).toContain("rounded-none");
    expect(root.className).not.toContain("rounded-full");
  });

  it("背景不透明度越界夹紧，异常值回落默认", () => {
    const low = render(Component, {
      props: { activity: "recording", opacity: 10 },
    });
    expect(low.container.querySelector('[role="status"]')?.getAttribute("style")).toContain(
      "--hud-opacity: 25%",
    );

    const high = render(Component, {
      props: { activity: "recording", opacity: 160 },
    });
    expect(high.container.querySelector('[role="status"]')?.getAttribute("style")).toContain(
      "--hud-opacity: 100%",
    );

    const invalid = render(Component, {
      props: { activity: "recording", opacity: Number.NaN },
    });
    expect(invalid.container.querySelector('[role="status"]')?.getAttribute("style")).toContain(
      "--hud-opacity: 75%",
    );
  });

  it("不透明窗口模式使用铺满窗口的实色容器，忽略形态与透明度但保留主题与描边", () => {
    render(Component, {
      props: {
        activity: "recording",
        opaque: true,
        accent: "sky",
        opacity: 80,
        shape: "rounded",
        theme: "light",
      },
    });

    const root = screen.getByRole("status");
    expect(root.getAttribute("data-hud-accent")).toBe("sky");
    expect(root.getAttribute("data-hud-theme")).toBe("light");
    expect(root.className).toContain("bg-hud-surface-solid");
    expect(root.className).toContain("rounded-none");
    expect(root.className).not.toContain("rounded-full");
    expect(root.className).not.toContain("rounded-[12px]");
    expect(root.className).toContain("border-hud-border");
    expect(root.getAttribute("style") ?? "").not.toContain("--hud-opacity");
  });

  it("透明窗口模式使用悬浮胶囊容器", () => {
    render(Component, {
      props: { activity: "recording", opaque: false },
    });

    const root = screen.getByRole("status");
    expect(root.getAttribute("data-hud-theme")).toBe("dark");
    expect(root.className).toContain("bg-hud-surface");
    expect(root.className).toContain("rounded-full");
    expect(root.className).toContain("border-hud-border");
    expect(root.className).toContain("shadow-[0_8px_24px_var(--hud-shadow)]");
  });

  it("关闭投影时不再生成投影类，避免被悬浮窗边界裁成矩形暗边", () => {
    render(Component, {
      props: { activity: "recording", opaque: false, shadow: false },
    });

    const root = screen.getByRole("status");
    expect(root.className).toContain("rounded-full");
    expect(root.className).not.toContain("shadow-[0_8px_24px_var(--hud-shadow)]");
  });
});
