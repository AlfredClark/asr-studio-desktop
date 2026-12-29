import { describe, expect, it } from "vitest";
import { ForegroundIoQueue } from "#libs/hooks/foreground-io";

function deferred<T>(): {
  promise: Promise<T>;
  resolve: (value: T) => void;
  reject: (reason: unknown) => void;
} {
  let resolve!: (value: T) => void;
  let reject!: (reason: unknown) => void;
  const promise = new Promise<T>((res, rej) => {
    resolve = res;
    reject = rej;
  });
  return { promise, resolve, reject };
}

describe("前台输入串行队列", () => {
  it("按提交顺序串行执行，前序完成前不启动后序", async () => {
    const queue = new ForegroundIoQueue();
    const order: number[] = [];
    const gate = deferred<void>();
    const first = queue.run(async () => {
      order.push(1);
      await gate.promise;
      order.push(2);
      return "a";
    });
    const second = queue.run(async () => {
      order.push(3);
      return "b";
    });

    await Promise.resolve();
    expect(order).toEqual([1]);

    gate.resolve();
    await expect(first).resolves.toBe("a");
    await expect(second).resolves.toBe("b");
    expect(order).toEqual([1, 2, 3]);
  });

  it("任务抛错后释放队列，后续任务继续执行", async () => {
    const queue = new ForegroundIoQueue();
    const failing = queue.run(async () => {
      throw new Error("boom");
    });
    const next = queue.run(async () => "ok");

    await expect(failing).rejects.toThrow("boom");
    await expect(next).resolves.toBe("ok");
  });

  it("同步抛错同样释放队列", async () => {
    const queue = new ForegroundIoQueue();
    const failing = queue.run(() => {
      throw new Error("sync boom");
    });
    const next = queue.run(async () => "after");

    await expect(failing).rejects.toThrow("sync boom");
    await expect(next).resolves.toBe("after");
  });
});
