import { describe, expect, it } from "vitest";
import {
  ShortcutCoordinator,
  canEnterShortcut,
  createIdleShortcutBusyState,
  type ShortcutChannel,
  type ShortcutGuardSnapshot,
} from "#libs/hooks/shortcut-coordinator";

const idleSnapshot: ShortcutGuardSnapshot = {
  recognizing: false,
  switching: false,
  serviceRunning: true,
};

function deferred(): { promise: Promise<void>; resolve: () => void } {
  let resolve!: () => void;
  const promise = new Promise<void>((res) => {
    resolve = res;
  });
  return { promise, resolve };
}

describe("快捷键入口守卫", () => {
  it("三路交错忙态按表判断", () => {
    const cases: {
      name: string;
      channel: ShortcutChannel;
      busy: Partial<ReturnType<typeof createIdleShortcutBusyState>>;
      snapshot: Partial<ShortcutGuardSnapshot>;
      expected: boolean;
    }[] = [
      {
        name: "语音空闲可进",
        channel: "voice",
        busy: {},
        snapshot: {},
        expected: true,
      },
      {
        name: "语音被指令占用阻断",
        channel: "voice",
        busy: { directive: true },
        snapshot: {},
        expected: false,
      },
      {
        name: "语音被识别中阻断",
        channel: "voice",
        busy: {},
        snapshot: { recognizing: true },
        expected: false,
      },
      {
        name: "语音被切换中阻断",
        channel: "voice",
        busy: {},
        snapshot: { switching: true },
        expected: false,
      },
      {
        name: "指令空闲可进",
        channel: "directive",
        busy: {},
        snapshot: {},
        expected: true,
      },
      {
        name: "指令被语音占用阻断",
        channel: "directive",
        busy: { voice: true },
        snapshot: {},
        expected: false,
      },
      {
        name: "指令被识别中阻断",
        channel: "directive",
        busy: {},
        snapshot: { recognizing: true },
        expected: false,
      },
      {
        name: "快捷收录服务未运行阻断",
        channel: "quickLexicon",
        busy: {},
        snapshot: { serviceRunning: false },
        expected: false,
      },
      {
        name: "快捷收录被语音占用阻断",
        channel: "quickLexicon",
        busy: { voice: true },
        snapshot: {},
        expected: false,
      },
      {
        name: "快捷收录被指令占用阻断",
        channel: "quickLexicon",
        busy: { directive: true },
        snapshot: {},
        expected: false,
      },
      {
        name: "快捷收录自身忙阻断",
        channel: "quickLexicon",
        busy: { quickLexicon: true },
        snapshot: {},
        expected: false,
      },
      {
        name: "快捷收录被识别中阻断",
        channel: "quickLexicon",
        busy: {},
        snapshot: { recognizing: true },
        expected: false,
      },
      {
        name: "快捷收录运行时空闲可进",
        channel: "quickLexicon",
        busy: {},
        snapshot: {},
        expected: true,
      },
    ];

    for (const item of cases) {
      const busy = { ...createIdleShortcutBusyState(), ...item.busy };
      const snapshot = { ...idleSnapshot, ...item.snapshot };
      expect(canEnterShortcut(item.channel, busy, snapshot), item.name).toBe(item.expected);
    }
  });

  it("语音启动中阻断指令与重复语音，释放后另一路停止键可用", async () => {
    const coordinator = new ShortcutCoordinator();
    const startPending = deferred();
    const voice = coordinator.run("voice", idleSnapshot, async () => {
      await startPending.promise;
      return "started";
    });

    expect(coordinator.isBusy("voice")).toBe(true);
    expect(coordinator.canEnter("voice", idleSnapshot)).toBe(false);
    expect(coordinator.canEnter("directive", idleSnapshot)).toBe(false);
    const blockedDirective = await coordinator.run("directive", idleSnapshot, async () => "nope");
    expect(blockedDirective).toEqual({ entered: false });

    startPending.resolve();
    await expect(voice).resolves.toEqual({ entered: true, value: "started" });
    expect(coordinator.snapshot()).toEqual(createIdleShortcutBusyState());

    // 录音进行中语音锁已释放：另一路指令停止键可以进入
    const directiveStop = await coordinator.run("directive", idleSnapshot, async () => "stopped");
    expect(directiveStop).toEqual({ entered: true, value: "stopped" });
  });

  it("识别中或切换中三路均忽略", async () => {
    const coordinator = new ShortcutCoordinator();
    for (const snapshot of [
      { ...idleSnapshot, recognizing: true },
      { ...idleSnapshot, switching: true },
    ]) {
      for (const channel of ["voice", "directive", "quickLexicon"] as const) {
        const result = await coordinator.run(channel, snapshot, async () => "should-not-run");
        expect(result).toEqual({ entered: false });
      }
    }
  });
});

describe("快捷键协调器异常释放", () => {
  it("任务抛错后对应锁释放，不永久阻塞后续入口", async () => {
    const coordinator = new ShortcutCoordinator();
    await expect(
      coordinator.run("voice", idleSnapshot, async () => {
        throw new Error("boom");
      }),
    ).rejects.toThrow("boom");

    expect(coordinator.isBusy("voice")).toBe(false);
    const next = await coordinator.run("directive", idleSnapshot, async () => "ok");
    expect(next).toEqual({ entered: true, value: "ok" });
    expect(coordinator.snapshot()).toEqual(createIdleShortcutBusyState());
  });

  it("不同通道释放互不影响", () => {
    const coordinator = new ShortcutCoordinator();
    expect(coordinator.tryEnter("voice", idleSnapshot)).toBe(true);
    expect(coordinator.tryEnter("directive", idleSnapshot)).toBe(false);
    coordinator.release("voice");
    expect(coordinator.tryEnter("directive", idleSnapshot)).toBe(true);
    expect(coordinator.isBusy("directive")).toBe(true);
    coordinator.release("directive");
    expect(coordinator.snapshot()).toEqual(createIdleShortcutBusyState());
  });
});
