<script lang="ts">
  // 服务控制面板：模型、识别语言与录音设备选择。
  import CardRow from "#components/common/card-row.svelte";
  import {
    Select,
    SelectContent,
    SelectItem,
    SelectTrigger,
    SelectValue,
  } from "#components/shadcn-svelte/select";
  import { m } from "#libs/i18n/paraglide/messages";
  import { configValue, updateConfig } from "#libs/hooks/config.svelte";
  import type { AsrLanguage } from "#libs/commands/types";
  import { toast } from "#libs/utils/toast";
  import {
    deviceLabel,
    restartService,
    selectDevice,
    selectModel,
    serviceState,
  } from "#libs/hooks/service.svelte";

  /** 服务运行中：模型下拉可切（自动停旧启新） */
  const running = $derived(serviceState.status?.state === "running");
  /** 启动中或切换中：整组控件禁用 */
  const transitioning = $derived(
    serviceState.switching || serviceState.status?.state === "starting",
  );

  /** 识别语言：后端配置为真值，水合前按中文渲染 */
  const asrLanguage = $derived(configValue("asr_language", "chinese"));

  /** 识别语言选项：值与后端 `AsrLanguage` 落盘标签一一对应 */
  const asrLanguageItems: { value: AsrLanguage; label: string }[] = [
    { value: "auto", label: m.service_asr_language_option_auto() },
    { value: "chinese", label: m.service_asr_language_option_chinese() },
  ];

  /** 识别语言变更：先落盘；运行中再走停旧启新，让加载期定格的参数立即生效 */
  async function handleAsrLanguageChange(value: string): Promise<void> {
    const language = asrLanguageItems.find((item) => item.value === value)?.value;
    if (!language || language === asrLanguage) return;
    if (!(await updateConfig({ asr_language: language }))) {
      toast.error(m.service_asr_language_update_failed());
      return;
    }
    toast.success(m.service_asr_language_updated());
    if (running && !(await restartService())) {
      toast.error(m.service_asr_language_restart_failed());
    }
  }
</script>

<CardRow label={m.service_model_label()} description={m.service_model_description()}>
  {#snippet control()}
    {#if serviceState.models.length > 0}
      <Select
        type="single"
        value={serviceState.selectedModel ?? undefined}
        items={serviceState.models.map((entry) => ({
          value: entry.id,
          label: entry.display_name,
        }))}
        onValueChange={(value) => void selectModel(value)}
        disabled={transitioning}
      >
        <SelectTrigger class="w-(--control-column-width)" aria-label={m.service_model_label()}>
          <SelectValue />
        </SelectTrigger>
        <SelectContent>
          {#each serviceState.models as entry (entry.id)}
            <SelectItem value={entry.id}>{entry.display_name}</SelectItem>
          {/each}
        </SelectContent>
      </Select>
    {:else}
      <p class="text-sm text-muted-foreground">{m.service_model_empty()}</p>
    {/if}
  {/snippet}
</CardRow>
<CardRow label={m.service_asr_language_label()} description={m.service_asr_language_description()}>
  {#snippet control()}
    <Select
      type="single"
      value={asrLanguage}
      items={asrLanguageItems}
      onValueChange={(value) => void handleAsrLanguageChange(value)}
      disabled={transitioning || serviceState.recording || serviceState.recognizing}
    >
      <SelectTrigger class="w-(--control-column-width)" aria-label={m.service_asr_language_label()}>
        <SelectValue />
      </SelectTrigger>
      <SelectContent>
        {#each asrLanguageItems as item (item.value)}
          <SelectItem value={item.value}>{item.label}</SelectItem>
        {/each}
      </SelectContent>
    </Select>
  {/snippet}
</CardRow>
<CardRow label={m.service_device_label()} description={m.service_device_description()}>
  {#snippet control()}
    {#if serviceState.devices.length > 0}
      <Select
        type="single"
        value={serviceState.selectedDevice ?? undefined}
        items={serviceState.devices.map((device) => ({
          value: device.id,
          label: deviceLabel(device),
        }))}
        onValueChange={(value) => void selectDevice(value)}
        disabled={serviceState.recording || serviceState.recognizing}
      >
        <SelectTrigger class="w-(--control-column-width)" aria-label={m.service_device_label()}>
          <SelectValue />
        </SelectTrigger>
        <SelectContent>
          {#each serviceState.devices as device (device.id)}
            <SelectItem value={device.id}>{deviceLabel(device)}</SelectItem>
          {/each}
        </SelectContent>
      </Select>
    {:else}
      <p class="text-sm text-muted-foreground">{m.service_device_empty()}</p>
    {/if}
  {/snippet}
</CardRow>
