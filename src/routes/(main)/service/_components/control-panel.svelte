<script lang="ts">
  // 服务控制面板（右栏）：状态徽标与启停录制按钮组、模型/设备/输出选择、
  // 粘贴恢复开关、快捷键录制行、快捷词库分组、句末标点输入；下方留空待扩展。
  // 按钮可用性派生与输入草稿全在内部，状态机收敛在 service/config/lexicon hooks。
  import { onDestroy } from "svelte";
  import { Badge } from "#components/shadcn-svelte/badge";
  import { Button } from "#components/shadcn-svelte/button";
  import { ScrollArea } from "#components/shadcn-svelte/scroll-area";
  import CardRow from "#components/common/card-row.svelte";
  import { Input } from "#components/shadcn-svelte/input";
  import ShortcutRecordRow from "#components/common/shortcut-record-row.svelte";
  import { Switch } from "#components/shadcn-svelte/switch";
  import {
    Select,
    SelectContent,
    SelectItem,
    SelectTrigger,
    SelectValue,
  } from "#components/shadcn-svelte/select";
  import { m } from "#libs/i18n/paraglide/messages";
  import { configValue, updateConfig } from "#libs/hooks/config.svelte";
  import type { AsrLanguage, NumberConversion, PasteShortcut } from "#libs/commands/types";
  import { toast } from "#libs/utils/toast";
  import { groupLabel, lexiconState } from "#libs/hooks/lexicon.svelte";
  import PinyinCorrectionDialog from "./pinyin-correction-dialog.svelte";
  import OutputMethodSelect from "#components/common/output-method-select.svelte";
  import {
    deviceLabel,
    cancelTranscription,
    refreshDevices,
    restartService,
    selectDevice,
    selectModel,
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

  /** 输出方式经共享下拉落盘（见 `output-method-select.svelte`），此处只判粘贴模式显隐 */

  /** 粘贴模式才展示恢复开关：水合前按粘贴默认渲染，避免首帧闪烁 */
  const isPasteMode = $derived(configValue("shortcut_output", "paste") === "paste");

  /** 粘贴方式选项：值与后端 `PasteShortcut` 落盘标签一一对应 */
  const pasteShortcutItems: { value: PasteShortcut; label: string }[] = [
    { value: "ctrl_v", label: m.service_paste_shortcut_option_ctrl_v() },
    { value: "ctrl_shift_v", label: m.service_paste_shortcut_option_ctrl_shift_v() },
  ];

  /** 粘贴方式经命令落盘后端；失败不乐观更新，下拉自动回滚 */
  async function handlePasteShortcutChange(value: string): Promise<void> {
    const shortcut = pasteShortcutItems.find((item) => item.value === value)?.value;
    if (!shortcut) return;
    if (await updateConfig({ shortcut_paste_shortcut: shortcut })) {
      toast.success(m.service_paste_shortcut_updated());
    } else {
      toast.error(m.service_paste_shortcut_update_failed());
    }
  }

  /** 恢复开关以后端配置为真值；水合前按关闭渲染 */
  const pasteRestore = $derived(configValue("shortcut_paste_restore", false));

  /** 恢复开关切换中禁用，避免重复提交 */
  let switchingRestore = $state(false);

  /** 恢复开关经命令落盘后端；失败不乐观更新，开关自动回滚 */
  async function handleRestoreChange(checked: boolean): Promise<void> {
    if (checked === pasteRestore || switchingRestore) return;
    switchingRestore = true;
    try {
      if (await updateConfig({ shortcut_paste_restore: checked })) {
        toast.success(m.service_output_restore_updated());
      } else {
        toast.error(m.service_output_restore_update_failed());
      }
    } finally {
      switchingRestore = false;
    }
  }

  /** 快捷词库已设快捷键：非空才展示目标分组选择 */
  const quickLexiconSet = $derived(configValue("shortcut_quick_lexicon", "") !== "");

  /** 快捷词库目标分组：存量分组被删后回滚全局分组 */
  const quickLexiconGroup = $derived.by(() => {
    const stored = configValue("quick_lexicon_group", "global");
    return lexiconState.value.groups.some((group) => group.id === stored) ? stored : "global";
  });

  /** 目标分组经命令落盘后端；失败不乐观更新，下拉自动回滚 */
  async function handleQuickLexiconGroupChange(value: string): Promise<void> {
    const target = lexiconState.value.groups.some((group) => group.id === value) ? value : "global";
    if (await updateConfig({ quick_lexicon_group: target })) {
      toast.success(m.settings_quick_lexicon_group_updated());
    } else {
      toast.error(m.settings_quick_lexicon_group_failed());
    }
  }

  /** 句末移除标点草稿：输入态本地持有，失焦/回车落盘；`null` 表示跟随后端值 */
  let stripPunctDraft = $state<string | null>(null);

  /** 数字转换：后端配置为真值，水合前按不转换渲染 */
  const numberConversion = $derived(configValue("number_conversion", "off"));

  /** 数字转换选项：值与后端 `NumberConversion` 落盘标签一一对应 */
  const numberConversionItems: { value: NumberConversion; label: string }[] = [
    { value: "off", label: m.settings_number_conversion_option_off() },
    { value: "digits", label: m.settings_number_conversion_option_digits() },
    { value: "chinese_lower", label: m.settings_number_conversion_option_chinese_lower() },
    { value: "chinese_upper", label: m.settings_number_conversion_option_chinese_upper() },
  ];

  /** 数字转换经命令落盘后端；失败不乐观更新，下拉自动回滚 */
  async function handleNumberConversionChange(value: string): Promise<void> {
    const mode = numberConversionItems.find((item) => item.value === value)?.value;
    if (!mode || mode === numberConversion) return;
    if (await updateConfig({ number_conversion: mode })) {
      toast.success(m.settings_number_conversion_updated());
    } else {
      toast.error(m.settings_number_conversion_update_failed());
    }
  }

  /** 句末移除标点经命令落盘后端（后端归一化去空格去重）；失败保留草稿，输入框不回滚 */
  async function handleStripPunctSave(): Promise<void> {
    const raw = stripPunctDraft;
    if (raw == null) return;
    if (await updateConfig({ strip_trailing_punct: raw })) {
      stripPunctDraft = null;
      toast.success(m.settings_strip_punct_updated());
    } else {
      toast.error(m.settings_strip_punct_update_failed());
    }
  }

  /** 切页销毁时刷一次草稿：用户输一半直接点左侧导航，失焦落盘不会触发 */
  onDestroy(() => {
    if (stripPunctDraft != null) void handleStripPunctSave();
  });

  /** 拼音纠正弹窗开关：草稿态收敛在弹窗内部，此处只持有开关 */
  let pinyinDialogOpen = $state(false);

  /** 拼音纠正启用状态：后端配置为真值，水合前按关闭渲染 */
  const pinyinEnabled = $derived(configValue("pinyin_correction_enabled", false));
  /** 拼音纠正已选规则数：水合前按 0 渲染 */
  const pinyinRulesCount = $derived(configValue("pinyin_correction_rules", []).length);
  /** 拼音纠正应用范围：水合前按默认全开渲染 */
  const pinyinApplyRecognition = $derived(configValue("pinyin_correction_apply_recognition", true));
  const pinyinApplyDirective = $derived(configValue("pinyin_correction_apply_directive", true));

  /** 拼音纠正设置项小文本：未启用 / 已启用 · 应用范围 · 已选数 */
  function pinyinStatus(): string {
    if (!pinyinEnabled) return m.service_pinyin_status_disabled();
    let targets = m.service_pinyin_targets_none();
    if (pinyinApplyRecognition && pinyinApplyDirective) {
      targets = m.service_pinyin_targets_both();
    } else if (pinyinApplyRecognition) {
      targets = m.service_pinyin_targets_recognition();
    } else if (pinyinApplyDirective) {
      targets = m.service_pinyin_targets_directive();
    }
    return `${m.service_pinyin_status_enabled()} · ${targets} · ${m.service_pinyin_selected_count({ count: pinyinRulesCount })}`;
  }
</script>

<ScrollArea class="h-full">
  <div class="flex flex-col gap-2 p-4">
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
    <CardRow
      label={m.service_asr_language_label()}
      description={m.service_asr_language_description()}
    >
      {#snippet control()}
        <Select
          type="single"
          value={asrLanguage}
          items={asrLanguageItems}
          onValueChange={(value) => void handleAsrLanguageChange(value)}
          disabled={transitioning || serviceState.recording || serviceState.recognizing}
        >
          <SelectTrigger
            class="w-(--control-column-width)"
            aria-label={m.service_asr_language_label()}
          >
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
    <CardRow label={m.service_output_label()} description={m.service_output_description()}>
      {#snippet control()}
        <OutputMethodSelect triggerClass="w-(--control-column-width)" />
      {/snippet}
    </CardRow>
    {#if isPasteMode}
      <CardRow
        label={m.service_paste_shortcut_label()}
        description={m.service_paste_shortcut_description()}
      >
        {#snippet control()}
          <Select
            type="single"
            value={configValue("shortcut_paste_shortcut", "ctrl_v")}
            items={pasteShortcutItems}
            onValueChange={(value) => void handlePasteShortcutChange(value)}
          >
            <SelectTrigger
              class="w-(--control-column-width)"
              aria-label={m.service_paste_shortcut_label()}
            >
              <SelectValue />
            </SelectTrigger>
            <SelectContent>
              <SelectItem value="ctrl_v">{m.service_paste_shortcut_option_ctrl_v()}</SelectItem>
              <SelectItem value="ctrl_shift_v">
                {m.service_paste_shortcut_option_ctrl_shift_v()}
              </SelectItem>
            </SelectContent>
          </Select>
        {/snippet}
      </CardRow>
      <CardRow
        label={m.service_output_restore_label()}
        description={m.service_output_restore_description()}
      >
        {#snippet control()}
          <Switch
            checked={pasteRestore}
            onCheckedChange={handleRestoreChange}
            disabled={switchingRestore}
            aria-label={m.service_output_restore_label()}
          />
        {/snippet}
      </CardRow>
    {/if}
    <CardRow label={m.settings_voice_label()} description={m.settings_voice_description()}>
      {#snippet control()}
        <ShortcutRecordRow kind="voice" />
      {/snippet}
    </CardRow>
    <CardRow label={m.settings_directive_label()} description={m.settings_directive_description()}>
      {#snippet control()}
        <ShortcutRecordRow kind="directive" />
      {/snippet}
    </CardRow>
    <CardRow
      label={m.settings_quick_lexicon_label()}
      description={m.settings_quick_lexicon_description()}
    >
      {#snippet control()}
        <ShortcutRecordRow kind="quick_lexicon" />
      {/snippet}
    </CardRow>
    {#if quickLexiconSet}
      <CardRow
        label={m.settings_quick_lexicon_group_label()}
        description={m.settings_quick_lexicon_group_description()}
      >
        {#snippet control()}
          <Select
            type="single"
            value={quickLexiconGroup}
            items={lexiconState.value.groups.map((group) => ({
              value: group.id,
              label: groupLabel(group),
            }))}
            onValueChange={(value) => void handleQuickLexiconGroupChange(value)}
          >
            <SelectTrigger
              class="w-(--control-column-width)"
              aria-label={m.settings_quick_lexicon_group_label()}
            >
              <SelectValue />
            </SelectTrigger>
            <SelectContent>
              {#each lexiconState.value.groups as group (group.id)}
                <SelectItem value={group.id}>{groupLabel(group)}</SelectItem>
              {/each}
            </SelectContent>
          </Select>
        {/snippet}
      </CardRow>
    {/if}
    <CardRow
      label={m.settings_number_conversion_label()}
      description={m.settings_number_conversion_description()}
    >
      {#snippet control()}
        <Select
          type="single"
          value={numberConversion}
          items={numberConversionItems}
          onValueChange={(value) => void handleNumberConversionChange(value)}
        >
          <SelectTrigger
            class="w-(--control-column-width)"
            aria-label={m.settings_number_conversion_label()}
          >
            <SelectValue />
          </SelectTrigger>
          <SelectContent>
            {#each numberConversionItems as item (item.value)}
              <SelectItem value={item.value}>{item.label}</SelectItem>
            {/each}
          </SelectContent>
        </Select>
      {/snippet}
    </CardRow>
    <CardRow
      label={m.settings_strip_punct_label()}
      description={m.settings_strip_punct_description()}
    >
      {#snippet control()}
        <Input
          value={stripPunctDraft ?? configValue("strip_trailing_punct", "")}
          placeholder={m.settings_strip_punct_placeholder()}
          aria-label={m.settings_strip_punct_label()}
          class="w-(--control-column-width)"
          oninput={(event) => (stripPunctDraft = event.currentTarget.value)}
          onblur={() => void handleStripPunctSave()}
          onkeydown={(event) => {
            if (event.key === "Enter") event.currentTarget.blur();
          }}
        />
      {/snippet}
    </CardRow>
    <CardRow
      label={m.service_pinyin_label()}
      description={m.service_pinyin_description()}
      value={pinyinStatus()}
    >
      {#snippet control()}
        <Button variant="outline" size="sm" onclick={() => (pinyinDialogOpen = true)}>
          {m.service_pinyin_configure()}
        </Button>
      {/snippet}
    </CardRow>
    <!-- 下方留空：将来新增设置直接往下加行 -->
    <div class="min-h-4 flex-1"></div>
  </div>
  <PinyinCorrectionDialog bind:open={pinyinDialogOpen} />
</ScrollArea>
