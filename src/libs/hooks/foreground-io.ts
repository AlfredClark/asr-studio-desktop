// 前台输入 Promise 串行队列：快捷收录抓取、语音文本输出与指令回放共用，
// 避免剪贴板与模拟按键互相污染；后端另有进程级阻塞锁兜底。
export class ForegroundIoQueue {
  private tail: Promise<void> = Promise.resolve();

  /** 串行执行任务：前序任务无论成功失败都会释放后续排队 */
  run<T>(task: () => Promise<T>): Promise<T> {
    const previous = this.tail;
    let release = (): void => {};
    this.tail = new Promise<void>((resolve) => {
      release = resolve;
    });
    return (async () => {
      await previous;
      try {
        return await task();
      } finally {
        release();
      }
    })();
  }
}

/** 模块级前台输入队列单例 */
export const foregroundIoQueue = new ForegroundIoQueue();

/** 在共享前台输入队列中执行任务：任务失败也会释放队列 */
export function withForegroundIoLock<T>(task: () => Promise<T>): Promise<T> {
  return foregroundIoQueue.run(task);
}
