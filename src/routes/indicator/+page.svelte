<script lang="ts">
  // 悬浮指示页：只读轮询快照并渲染 HUD，首帧渲染后通知后端放行显示。
  // 不挂载主窗口副作用（配置水合、快捷键/关闭监听、ErrorBoundary），因此无需 capability。
  import { onMount, tick } from "svelte";
  import RecordingIndicatorPill from "#components/common/recording-indicator-pill.svelte";
  import commands from "#libs/commands";
  import type { IndicatorAccent, IndicatorShape, IndicatorTheme } from "#libs/commands/types";
  import {
    INDICATOR_ACTIVE_INTERVAL_MS,
    INDICATOR_IDLE_INTERVAL_MS,
    createIndicatorPoller,
    resolveIndicatorTheme,
  } from "#libs/hooks/indicator.svelte";

  const poller = createIndicatorPoller({
    activeMs: INDICATOR_ACTIVE_INTERVAL_MS,
    idleMs: INDICATOR_IDLE_INTERVAL_MS,
  });

  const snapshot = $derived(poller.state.snapshot);
  const activity = $derived(
    snapshot != null && snapshot.activity !== "idle" ? snapshot.activity : null,
  );
  const opaque = $derived(snapshot?.opaque ?? false);
  const accent = $derived<IndicatorAccent>(snapshot?.accent ?? "signal_red");
  const opacity = $derived(snapshot?.opacity ?? 75);
  const shape = $derived<IndicatorShape>(snapshot?.shape ?? "pill");
  const rawTheme = $derived<IndicatorTheme>(snapshot?.theme ?? "dark");
  const theme = $derived(resolveIndicatorTheme(rawTheme));
  const border = $derived(snapshot?.border ?? true);
  const recognizingKind = $derived(snapshot?.recognizing_kind ?? "text");

  onMount(() => {
    let stopped = false;
    let stopPolling: (() => void) | null = null;

    void (async () => {
      // 先完成一次快照与渲染，再上报就绪，避免后台放行显示时看到空白/错位首帧
      await poller.pollOnce();
      if (stopped) return;
      await tick();
      if (stopped) return;
      await commands.indicatorOverlayReady().result();
      if (stopped) return;
      stopPolling = poller.start();
    })();

    return () => {
      stopped = true;
      stopPolling?.();
    };
  });
</script>

<main
  data-hud-theme={theme}
  class={[
    "flex h-screen w-screen items-center justify-center overflow-hidden",
    opaque && "bg-hud-surface-solid",
  ]}
>
  {#if activity}
    <RecordingIndicatorPill
      {activity}
      level={snapshot?.level ?? 0}
      {opaque}
      {accent}
      {opacity}
      {shape}
      {theme}
      {border}
      {recognizingKind}
      notice={snapshot?.notice ?? null}
      shadow={false}
    />
  {/if}
</main>
