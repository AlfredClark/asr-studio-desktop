// 三路快捷键并发协调：语音 / 指令 / 快捷收录操作锁与入口守卫。
// 语义：语音与指令互斥（启动/停止各自成对，录音中另一路停止键可用），
// 识别中或切换中三路均忽略；快捷收录还要求服务处于运行态。
export type ShortcutChannel = "voice" | "directive" | "quickLexicon";

/** 入口守卫读取的运行时状态快照 */
export interface ShortcutGuardSnapshot {
  /** 正在识别 */
  recognizing: boolean;
  /** 正在切换服务/模型 */
  switching: boolean;
  /** 服务运行中（仅快捷收录入口要求） */
  serviceRunning: boolean;
}

/** 三路操作锁状态 */
export interface ShortcutBusyState {
  voice: boolean;
  directive: boolean;
  quickLexicon: boolean;
}

/** 初始操作锁状态：三路空闲 */
export function createIdleShortcutBusyState(): ShortcutBusyState {
  return { voice: false, directive: false, quickLexicon: false };
}

/** 判断某路是否正忙 */
export function isShortcutBusy(busy: ShortcutBusyState, channel: ShortcutChannel): boolean {
  return busy[channel];
}

/** 纯入口守卫：决定某路快捷键事件当前能否进入处理流程 */
export function canEnterShortcut(
  channel: ShortcutChannel,
  busy: ShortcutBusyState,
  snapshot: ShortcutGuardSnapshot,
): boolean {
  switch (channel) {
    case "voice":
    case "directive":
      return !busy.voice && !busy.directive && !snapshot.recognizing && !snapshot.switching;
    case "quickLexicon":
      return (
        !busy.quickLexicon &&
        !busy.voice &&
        !busy.directive &&
        !snapshot.recognizing &&
        !snapshot.switching &&
        snapshot.serviceRunning
      );
  }
}

/** 单次进入结果：未通过守卫时 `entered === false`，不执行任务 */
export interface ShortcutRunResult<T> {
  entered: boolean;
  value?: T;
}

/** 三路快捷键并发协调器：持有操作锁并在任务结束（含异常）时释放 */
export class ShortcutCoordinator {
  private busy: ShortcutBusyState = createIdleShortcutBusyState();

  /** 当前某路是否占用中 */
  isBusy(channel: ShortcutChannel): boolean {
    return isShortcutBusy(this.busy, channel);
  }

  /** 当前锁状态副本（测试与诊断） */
  snapshot(): ShortcutBusyState {
    return { ...this.busy };
  }

  /** 仅判断入口守卫，不改变锁状态 */
  canEnter(channel: ShortcutChannel, snapshot: ShortcutGuardSnapshot): boolean {
    return canEnterShortcut(channel, this.busy, snapshot);
  }

  /** 尝试进入：通过守卫则置对应锁并返回真 */
  tryEnter(channel: ShortcutChannel, snapshot: ShortcutGuardSnapshot): boolean {
    if (!this.canEnter(channel, snapshot)) return false;
    this.busy[channel] = true;
    return true;
  }

  /** 释放某路锁 */
  release(channel: ShortcutChannel): void {
    this.busy[channel] = false;
  }

  /** 守卫通过后执行任务，任务成功或抛错都会释放锁 */
  async run<T>(
    channel: ShortcutChannel,
    snapshot: ShortcutGuardSnapshot,
    task: () => Promise<T>,
  ): Promise<ShortcutRunResult<T>> {
    if (!this.tryEnter(channel, snapshot)) return { entered: false };
    try {
      return { entered: true, value: await task() };
    } finally {
      this.release(channel);
    }
  }
}
