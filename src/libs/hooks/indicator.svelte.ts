// 录制/识别指示快照的只读轮询：悬浮窗与主窗口兜底共用 `indicator_snapshot` 命令，
// 不依赖 Tauri 事件与额外 capability；调用方按活跃态自适应间隔（活跃高频、空闲低频）。
import { MediaQuery } from "svelte/reactivity";
import commands from "#libs/commands";
import { reportCommandFailure } from "#libs/commands/cores";
import type { IndicatorSnapshot, IndicatorTheme } from "#libs/commands/types";

/** 浮窗主题解析后的实际外观：仅深色或浅色 */
export type ResolvedIndicatorTheme = "dark" | "light";

/** 系统浅色偏好：与颜色模式同源口径，环境不支持 media query 时按深色 */
const prefersLight =
  typeof window !== "undefined" && typeof window.matchMedia === "function"
    ? new MediaQuery("(prefers-color-scheme: light)")
    : { current: false };

/** 解析浮窗主题：`system` 跟随系统深浅并保持响应式，未知值回落深色；`systemPrefersLight` 缺省读媒体查询 */
export function resolveIndicatorTheme(
  theme: IndicatorTheme,
  systemPrefersLight: boolean = prefersLight.current,
): ResolvedIndicatorTheme {
  if (theme === "light") return "light";
  if (theme === "system") return systemPrefersLight ? "light" : "dark";
  return "dark";
}

/** 悬浮窗活跃态轮询间隔（毫秒）：约 25Hz，足够驱动电平条顺滑变化 */
export const INDICATOR_ACTIVE_INTERVAL_MS = 40;
/** 悬浮窗空闲态轮询间隔（毫秒） */
export const INDICATOR_IDLE_INTERVAL_MS = 150;
/** 主窗口兜底接管指示时的刷新间隔（毫秒） */
export const INDICATOR_FALLBACK_ACTIVE_MS = 40;
/** 主窗口兜底在悬浮窗接管时的探测间隔（毫秒）：只感知能力变化，避免双窗口重复 25Hz */
export const INDICATOR_FALLBACK_PROBE_MS = 500;

/** 轮询器持有的响应式快照状态 */
export interface IndicatorPollerState {
  /** 最近一次成功快照；尚未返回时为 `null` */
  snapshot: IndicatorSnapshot | null;
}

/** 轮询器配置：活跃与空闲两档间隔，由 `isActive` 判定切换 */
export interface IndicatorPollerOptions {
  /** 活跃态轮询间隔（毫秒） */
  activeMs: number;
  /** 空闲/降级态轮询间隔（毫秒） */
  idleMs: number;
  /** 判定快照是否活跃；缺省按展示态非 `idle` */
  isActive?: (snapshot: IndicatorSnapshot | null) => boolean;
}

/** 指示快照轮询器：显式 `pollOnce` 与自调度循环 `start`，便于首帧就绪握手与卸载清理 */
export interface IndicatorPoller {
  /** 响应式快照状态，组件读取后随每次成功轮询更新 */
  readonly state: IndicatorPollerState;
  /** 立即拉取一次快照；失败保留旧值并上报，返回 `null` */
  pollOnce(): Promise<IndicatorSnapshot | null>;
  /** 启动自适应间隔轮询；返回幂等的停止函数 */
  start(): () => void;
}

/** 默认活跃判定：展示态非 `idle` 即高频刷新 */
const defaultIsActive = (snapshot: IndicatorSnapshot | null): boolean =>
  snapshot != null && snapshot.activity !== "idle";

/** 创建指示快照轮询器：每次成功轮询后用最新快照决定下一次间隔 */
export function createIndicatorPoller(options: IndicatorPollerOptions): IndicatorPoller {
  const state = $state<IndicatorPollerState>({ snapshot: null });
  const isActive = options.isActive ?? defaultIsActive;

  async function pollOnce(): Promise<IndicatorSnapshot | null> {
    const result = await commands.indicatorSnapshot().result();
    if (result.status === "error") {
      reportCommandFailure("[indicator] failed to poll snapshot", result.error);
      return null;
    }
    state.snapshot = result.data;
    return result.data;
  }

  function start(): () => void {
    let stopped = false;
    let timer: ReturnType<typeof setTimeout> | null = null;

    function schedule(delay: number): void {
      if (stopped) return;
      timer = setTimeout(() => {
        void tick();
      }, delay);
    }

    async function tick(): Promise<void> {
      const latest = await pollOnce();
      if (stopped) return;
      // 失败时回落空闲间隔，避免后端异常期间 25Hz 刷错误日志
      const active = latest != null && isActive(latest);
      schedule(active ? options.activeMs : options.idleMs);
    }

    void tick();
    return () => {
      stopped = true;
      if (timer != null) {
        clearTimeout(timer);
        timer = null;
      }
    };
  }

  return { state, pollOnce, start };
}
