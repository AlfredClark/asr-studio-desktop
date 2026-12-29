<script lang="ts">
  // 服务控制面板顶部：状态徽标、录制/取消、刷新设备与启停按钮。
  import { Badge } from "#components/shadcn-svelte/badge";
  import { Button } from "#components/shadcn-svelte/button";
  import { m } from "#libs/i18n/paraglide/messages";
  import { configValue } from "#libs/hooks/config.svelte";
  import {
    cancelTranscription,
    refreshDevices,
    serviceState,
    startService,
    startTestRecording,
    stopService,
    stopTestRecording,
  } from "#libs/hooks/service.svelte";

  /** 服务运行中：录制按钮可用，模型下拉可切（自动停旧启新） */
  const running = $derived(serviceState.status?.state === "running");
  /** 启动中或切换中：整组控件禁用 */
  const transitioning = $derived(
    serviceState.switching || serviceState.status?.state === "starting",
  );

  /** 状态徽标文案：四态一一对应，未水合按停止渲染 */
  function statusLabel(): string {
    switch (serviceState.status?.state) {
      case "running":
        return m.service_status_running();
      case "starting":
        return m.service_status_starting();
      default:
        return m.service_status_stopped();
    }
  }

  /** 后端徽标文案：配置的服务模式为准；外部模式附带端口 */
  function backendLabel(): string {
    if (configValue("service_mode", "internal") === "external") {
      return m.service_backend_external({ port: configValue("service_port", 6006) });
    }
    return m.service_backend_internal();
  }

  /** 录制按钮是否可点：运行中、未录制、未识别、未切换且已选设备 */
  const canRecord = $derived(
    running &&
      !serviceState.recording &&
      !serviceState.recognizing &&
      !serviceState.switching &&
      serviceState.selectedDevice != null,
  );
</script>

<div class="flex shrink-0 items-center justify-between gap-2">
  <div class="flex shrink-0 items-center gap-2">
    <Badge variant={running ? "default" : "secondary"}>
      {serviceState.switching ? m.service_switching() : statusLabel()}
    </Badge>
    <Badge variant="outline">{backendLabel()}</Badge>
  </div>
  <div class="flex shrink-0 items-center gap-2">
    {#if serviceState.recording}
      <Button variant="destructive" size="sm" onclick={() => void stopTestRecording()}>
        {m.service_record_stop()}
      </Button>
    {:else if serviceState.recognizing}
      <Button variant="outline" size="sm" onclick={() => void cancelTranscription()}>
        {m.service_cancel_recognition()}
      </Button>
    {:else}
      <Button
        variant="outline"
        size="sm"
        onclick={() => void startTestRecording()}
        disabled={!canRecord}
      >
        {m.service_record_start()}
      </Button>
    {/if}
    <Button
      variant="ghost"
      size="sm"
      onclick={() => void refreshDevices()}
      disabled={serviceState.recording || serviceState.recognizing}
    >
      {m.service_device_refresh()}
    </Button>
    {#if running}
      <Button
        variant="outline"
        size="sm"
        onclick={() => void stopService()}
        disabled={serviceState.switching}
      >
        {m.service_stop()}
      </Button>
    {:else}
      <Button
        size="sm"
        onclick={() => void startService()}
        disabled={transitioning || serviceState.selectedModel == null}
      >
        {m.service_start()}
      </Button>
    {/if}
  </div>
</div>
