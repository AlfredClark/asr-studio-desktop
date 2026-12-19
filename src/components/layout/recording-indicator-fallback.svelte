<script lang="ts">
  // 主窗口兜底指示：悬浮窗不可用时（Wayland / 创建失败降级等）按设置贴窗口上方/下方居中。
  // 仅本地进入录制/识别且配置开关打开时轮询；悬浮窗接管后降为低频探测，避免双窗口重复 25Hz。
  import type {
    IndicatorAccent,
    IndicatorPosition,
    IndicatorShape,
    IndicatorTheme,
  } from "#libs/commands/types";
  import RecordingIndicatorPill from "#components/common/recording-indicator-pill.svelte";
  import { configValue } from "#libs/hooks/config.svelte";
  import {
    INDICATOR_FALLBACK_ACTIVE_MS,
    INDICATOR_FALLBACK_PROBE_MS,
    createIndicatorPoller,
    resolveIndicatorTheme,
  } from "#libs/hooks/indicator.svelte";
  import { serviceState } from "#libs/hooks/service.svelte";

  /** 录制指示开关：后端配置为真值，水合前按默认开启渲染 */
  const enabled = $derived(configValue("show_recording_indicator", true));
  /** 浮窗位置：与桌面悬浮窗共用配置，水合前按默认下方渲染 */
  const indicatorPosition = $derived<IndicatorPosition>(
    configValue("indicator_position", "bottom"),
  );
  /** 浮窗间距（逻辑像素）：与桌面悬浮窗共用配置，水合前按默认 64 渲染 */
  const indicatorMargin = $derived(configValue("indicator_margin", 64));
  /** 浮窗样式：与桌面悬浮窗共用配置，水合前按默认外观渲染 */
  const indicatorAccent = $derived<IndicatorAccent>(configValue("indicator_accent", "signal_red"));
  const indicatorOpacity = $derived(configValue("indicator_opacity", 75));
  const indicatorShape = $derived<IndicatorShape>(configValue("indicator_shape", "pill"));
  const indicatorTheme = $derived<IndicatorTheme>(configValue("indicator_theme", "dark"));
  const resolvedIndicatorTheme = $derived(resolveIndicatorTheme(indicatorTheme));
  const indicatorBorder = $derived(configValue("indicator_border", true));
  /** 本地录制/识别态：决定兜底是否需要工作，避免窗口空闲时常驻轮询 */
  const localActive = $derived(serviceState.recording || serviceState.recognizing);
  const active = $derived(enabled && localActive);

  const poller = createIndicatorPoller({
    activeMs: INDICATOR_FALLBACK_ACTIVE_MS,
    idleMs: INDICATOR_FALLBACK_PROBE_MS,
    // 仅悬浮窗不可用时才需要 25Hz；可用时低频探测即可感知降级切换
    isActive: (snapshot) => snapshot != null && !snapshot.overlay_available,
  });

  $effect(() => {
    if (!active) return;
    return poller.start();
  });

  const snapshot = $derived(poller.state.snapshot);
  const visible = $derived(active && snapshot != null && !snapshot.overlay_available);
  const activity: "recording" | "recognizing" = $derived(
    serviceState.recording ? "recording" : "recognizing",
  );
  const recognizingKind = $derived(snapshot?.recognizing_kind ?? "text");
</script>

{#if visible && snapshot != null}
  <div
    class="pointer-events-none fixed left-1/2 z-50 -translate-x-1/2"
    style={indicatorPosition === "top"
      ? `top: ${indicatorMargin}px`
      : `bottom: ${indicatorMargin}px`}
  >
    <RecordingIndicatorPill
      {activity}
      level={snapshot.level ?? 0}
      accent={indicatorAccent}
      opacity={indicatorOpacity}
      shape={indicatorShape}
      theme={resolvedIndicatorTheme}
      border={indicatorBorder}
      {recognizingKind}
    />
  </div>
{/if}
