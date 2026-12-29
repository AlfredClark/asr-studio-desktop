<script lang="ts">
  // 录制/识别悬浮指示胶囊：纯显示、固定紧凑尺寸，颜色走 HUD 令牌并支持深/浅主题与强调色。
  // 录音态：强调色呼吸圆点 + 9 柱单波流动菱形波形；识别态：旋转指示 + 文案 + 三点错峰明灭。
  import CheckIcon from "@lucide/svelte/icons/check";
  import CircleAlertIcon from "@lucide/svelte/icons/circle-alert";
  import type {
    IndicatorAccent,
    IndicatorNotice,
    IndicatorRecognitionKind,
    IndicatorShape,
  } from "#libs/commands/types";
  import type { ResolvedIndicatorTheme } from "#libs/hooks/indicator.svelte";
  import { m } from "#libs/i18n/paraglide/messages";

  /** 样式默认值与范围：与后端 `cores/config.rs` 的 `INDICATOR_OPACITY_*` 保持同步 */
  const INDICATOR_OPACITY_MIN = 25;
  const INDICATOR_OPACITY_MAX = 100;
  const INDICATOR_OPACITY_DEFAULT = 75;
  /** 圆角形态到圆角类名的映射；不透明回退强制 `rounded-none` */
  const SHAPE_CLASS: Record<IndicatorShape, string> = {
    pill: "rounded-full",
    rounded: "rounded-[12px]",
    square: "rounded-none",
  };
  /** 识别态右侧三点：4px 圆点 × 3 + 4px 间距，错峰延迟（ms）形成依次明灭 */
  const RECOGNIZING_DOT_DELAYS_MS = [0, 160, 320] as const;
  /** 流动波形：9 柱 × 3px + 8 间距 × 5px = 67px，高度上下限（px） */
  const FLOW_BAR_COUNT = 9;
  const FLOW_MIN_HEIGHT = 2.5;
  const FLOW_MAX_HEIGHT = 22;
  /** 菱形包络与两端渐淡不透明度（中心最高/最实） */
  const FLOW_ENVELOPE = [0.26, 0.48, 0.7, 0.88, 1, 0.88, 0.7, 0.48, 0.26] as const;
  const FLOW_OPACITY = [0.5, 0.68, 0.84, 0.94, 1, 0.94, 0.84, 0.68, 0.5] as const;
  /** 行波参数：左低右高的相位递进决定流动方向 */
  const FLOW_PHASE_STEP = 0.78;
  const FLOW_RAD_PER_SEC = 4.6;
  /** 帧率上限约 30fps：波形在 260×44 窗口内足够顺滑，降低 WebKit 局部重绘压力 */
  const FLOW_FRAME_MS = 1000 / 30;
  const FLOW_BARS = Array.from({ length: FLOW_BAR_COUNT }, (_, index) => index);

  let {
    activity,
    level = 0,
    opaque = false,
    shadow = true,
    accent = "signal_red",
    opacity = INDICATOR_OPACITY_DEFAULT,
    shape = "pill",
    theme = "dark",
    border = true,
    recognizingKind = "text",
    notice = null,
  }: {
    /** 展示活动态：录音、识别、指令执行或短暂通知 */
    activity: "recording" | "recognizing" | "executing_directive" | "notice";
    /** 最新归一化音频电平（0..1），仅录音态驱动流动波形 */
    level?: number;
    /** 不透明窗口模式：Linux 无合成器透明回退，容器为铺满窗口的矩形 */
    opaque?: boolean;
    /** 是否绘制外投影；独立悬浮窗与窗口同尺寸会裁切投影，可关闭避免矩形暗边 */
    shadow?: boolean;
    /** 指示图形强调色（录音圆点、流动波形、识别旋转指示） */
    accent?: IndicatorAccent;
    /** 透明窗口背景不透明度（百分比，25..=100），不透明回退忽略 */
    opacity?: number;
    /** 透明窗口圆角形态，不透明回退忽略并固定直角 */
    shape?: IndicatorShape;
    /** 已解析的浮窗主题（深色 / 浅色）；`system` 由调用方先解析 */
    theme?: ResolvedIndicatorTheme;
    /** 是否显示 1px 边框；颜色由当前主题的 `--hud-border` 决定 */
    border?: boolean;
    /** 识别场景：文本识别或指令匹配，决定识别态文案 */
    recognizingKind?: IndicatorRecognitionKind;
    /** 通知态载荷（收录结果或指令执行结果） */
    notice?: IndicatorNotice | null;
  } = $props();

  /** 夹紧并过滤异常电平值，保证波形高度稳定渲染 */
  const normalizedLevel = $derived(Number.isFinite(level) ? Math.min(1, Math.max(0, level)) : 0);

  /** 夹紧并取整背景不透明度，异常值回落默认 */
  const normalizedOpacity = $derived(
    Number.isFinite(opacity)
      ? Math.round(Math.min(INDICATOR_OPACITY_MAX, Math.max(INDICATOR_OPACITY_MIN, opacity)))
      : INDICATOR_OPACITY_DEFAULT,
  );

  /** 容器外观：透明窗口按配置取圆角与不透明度，不透明窗口铺满窗口；描边颜色随主题令牌变化 */
  const surfaceClass = $derived(
    [
      opaque ? "rounded-none" : (SHAPE_CLASS[shape] ?? SHAPE_CLASS.pill),
      opaque ? "bg-hud-surface-solid" : "bg-hud-surface",
      border ? "border border-hud-border" : "",
      !opaque && shadow ? "shadow-[0_8px_24px_var(--hud-shadow)]" : "",
    ]
      .filter(Boolean)
      .join(" "),
  );

  /** 透明窗口模式下以配置百分比覆写主题底色不透明度；不透明回退不写变量 */
  const surfaceStyle = $derived(opaque ? undefined : `--hud-opacity: ${normalizedOpacity}%;`);

  /** 识别态文案：按触发场景区分文本与指令 */
  const recognizingLabel = $derived(
    recognizingKind === "directive"
      ? m.indicator_recognizing_directive()
      : m.indicator_recognizing_text(),
  );

  /** 通知态文案：按通知类型区分收录结果、指令执行结果与指令未命中 */
  const noticeLabel = $derived.by(() => {
    if (!notice) return "";
    if (notice.kind === "directive_missed") {
      return notice.text.trim() === ""
        ? m.indicator_directive_missed()
        : m.indicator_directive_missed_text({ text: notice.text });
    }
    return notice.kind === "directive"
      ? m.indicator_directive_executed({ text: notice.text })
      : m.indicator_quick_lexicon_added({ text: notice.text });
  });

  /** 行波相位（弧度）：由动画循环按时间推进 */
  let wavePhase = $state(0);

  /** 按菱形包络 × 音量 × 行波计算每根柱的高度与不透明度； 高度取整到逻辑像素，避免透明 Wayland 表面局部重绘时小数高度残留在亚像素边缘形成亮点 */
  const waveBars = $derived(
    FLOW_BARS.map((index) => {
      const wave = 0.5 + 0.5 * Math.sin(wavePhase - index * FLOW_PHASE_STEP);
      const envelope = FLOW_ENVELOPE[index] ?? 0;
      const rawHeight =
        FLOW_MIN_HEIGHT +
        (FLOW_MAX_HEIGHT - FLOW_MIN_HEIGHT) *
          envelope *
          (0.18 + 0.82 * normalizedLevel) *
          (0.28 + 0.72 * wave);
      const height = Math.round(rawHeight);
      const opacity =
        (FLOW_OPACITY[index] ?? 1) * (0.45 + 0.55 * Math.min(1, height / FLOW_MAX_HEIGHT));
      return { height, opacity };
    }),
  );

  // 仅录音态运行流动动画；识别态或组件销毁时立即取消 rAF，减少不可见窗口开销
  $effect(() => {
    if (activity !== "recording") return;
    if (
      typeof window === "undefined" ||
      typeof requestAnimationFrame === "undefined" ||
      window.matchMedia?.("(prefers-reduced-motion: reduce)").matches
    ) {
      return;
    }
    let frame = 0;
    let last = 0;
    const tick = (now: number): void => {
      if (now - last >= FLOW_FRAME_MS) {
        last = now;
        wavePhase = (now / 1000) * FLOW_RAD_PER_SEC;
      }
      frame = requestAnimationFrame(tick);
    };
    frame = requestAnimationFrame(tick);
    return () => cancelAnimationFrame(frame);
  });
</script>

<div
  role="status"
  data-hud-accent={accent}
  data-hud-theme={theme}
  style={surfaceStyle}
  class="flex h-11 w-[260px] shrink-0 items-center gap-[10px] px-[14px] text-hud-foreground select-none {surfaceClass}"
>
  {#if activity === "recording"}
    <span class="relative flex size-[10px] shrink-0" aria-hidden="true">
      <span
        class="absolute inline-flex size-full rounded-full bg-hud-signal opacity-60 motion-safe:animate-ping"
      ></span>
      <span class="relative inline-flex size-[10px] rounded-full bg-hud-signal"></span>
    </span>
    <span class="min-w-0 flex-1 truncate text-[13px] leading-none font-medium">
      {m.indicator_listening()}
    </span>
    <span class="flex h-[22px] w-[67px] shrink-0 items-center gap-[5px]" aria-hidden="true">
      {#each FLOW_BARS as index (index)}
        {const bar = $derived(waveBars[index])}
        <span
          data-wave-bar={index}
          class="w-[3px] shrink-0 rounded-full bg-hud-signal"
          style:height={`${bar?.height ?? Math.round(FLOW_MIN_HEIGHT)}px`}
          style:opacity={bar?.opacity.toFixed(3) ?? 0.45}
        ></span>
      {/each}
    </span>
  {:else if activity === "executing_directive"}
    <span
      class="size-[12px] shrink-0 rounded-full border-2 border-hud-signal-soft border-t-hud-signal motion-safe:animate-spin"
      aria-hidden="true"
    ></span>
    <span class="min-w-0 flex-1 truncate text-[13px] leading-none font-medium">
      {m.indicator_executing_directive()}
    </span>
  {:else if activity === "notice"}
    {#if notice?.kind === "directive_missed"}
      <span
        data-notice-icon="missed"
        class="flex size-[18px] shrink-0 items-center justify-center rounded-full bg-hud-foreground/10 text-hud-foreground"
        aria-hidden="true"
      >
        <CircleAlertIcon class="size-3.5" strokeWidth={2.5} />
      </span>
    {:else}
      <span
        data-notice-icon="check"
        class="flex size-[18px] shrink-0 items-center justify-center rounded-full bg-hud-signal/15 text-hud-signal"
        aria-hidden="true"
      >
        <CheckIcon class="size-3" strokeWidth={3} />
      </span>
    {/if}
    <span class="min-w-0 flex-1 truncate text-[13px] leading-none font-medium">
      {noticeLabel}
    </span>
  {:else}
    <span
      class="size-[12px] shrink-0 rounded-full border-2 border-hud-signal-soft border-t-hud-signal motion-safe:animate-spin"
      aria-hidden="true"
    ></span>
    <span class="min-w-0 flex-1 truncate text-[13px] leading-none font-medium">
      {recognizingLabel}
    </span>
    <span
      class="flex h-[14px] w-[28px] shrink-0 items-center justify-end gap-[4px]"
      aria-hidden="true"
    >
      {#each RECOGNIZING_DOT_DELAYS_MS as delay (delay)}
        <span
          data-recognizing-dot
          class="size-[4px] shrink-0 rounded-full bg-hud-foreground opacity-45 motion-safe:animate-hud-dot-pulse"
          style:animation-delay={`${delay}ms`}
        ></span>
      {/each}
    </span>
  {/if}
</div>
