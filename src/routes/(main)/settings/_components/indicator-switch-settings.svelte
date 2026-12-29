<script lang="ts">
  // 浮窗设置：三个提醒开关与收录提醒时长滑块；开关落盘失败不乐观更新。
  import { configValue, updateConfig } from "#libs/hooks/config.svelte";
  import { Slider } from "#components/shadcn-svelte/slider";
  import { Switch } from "#components/shadcn-svelte/switch";
  import CardRow from "#components/common/card-row.svelte";
  import { m } from "#libs/i18n/paraglide/messages";
  import { toast } from "#libs/utils/toast";
  import {
    NOTICE_DURATION_DEFAULT_MS,
    NOTICE_DURATION_MAX_S,
    NOTICE_DURATION_MIN_S,
    NOTICE_DURATION_STEP_S,
    formatNoticeDuration,
  } from "./indicator-settings-model";

  /** 录音浮窗开关以后端配置为真值；水合前按默认开启渲染 */
  const showRecordingIndicator = $derived(configValue("show_recording_indicator", true));
  /** 快捷收录提醒开关以后端配置为真值；水合前按默认开启渲染 */
  const showQuickLexiconNotice = $derived(configValue("show_quick_lexicon_notice", true));
  /** 指令执行提醒开关以后端配置为真值；水合前按默认开启渲染 */
  const showDirectiveNotice = $derived(configValue("show_directive_notice", true));
  /** 快捷收录提醒时长（毫秒）以后端配置为真值；水合前按默认 2 秒渲染 */
  const quickLexiconNoticeDurationMs = $derived(
    configValue("quick_lexicon_notice_duration_ms", NOTICE_DURATION_DEFAULT_MS),
  );
  const noticeDuration = $derived(quickLexiconNoticeDurationMs / 1000);

  /** 各控件落盘进行中时禁用对应控件，避免重复提交 */
  let switchingIndicator = $state(false);
  let switchingQuickLexiconNotice = $state(false);
  let switchingDirectiveNotice = $state(false);
  let savingNoticeDuration = $state(false);
  /** 提醒时长滑块拖动中的本地预览值；`null` 表示跟随后端值 */
  let noticeDurationPreview = $state<number | null>(null);
  const shownNoticeDuration = $derived(noticeDurationPreview ?? noticeDuration);

  /** 录音浮窗开关经命令落盘后端，即时控制悬浮窗与兜底；失败不乐观更新，开关自动回滚。 */
  async function handleRecordingIndicatorChange(checked: boolean): Promise<void> {
    if (checked === showRecordingIndicator || switchingIndicator) return;
    switchingIndicator = true;
    try {
      if (await updateConfig({ show_recording_indicator: checked })) {
        toast.success(m.settings_indicator_updated());
      } else {
        toast.error(m.settings_indicator_update_failed());
      }
    } finally {
      switchingIndicator = false;
    }
  }

  /** 收录提醒开关经命令落盘后端；失败不乐观更新，开关自动回滚 */
  async function handleQuickLexiconNoticeChange(checked: boolean): Promise<void> {
    if (checked === showQuickLexiconNotice || switchingQuickLexiconNotice) return;
    switchingQuickLexiconNotice = true;
    try {
      if (await updateConfig({ show_quick_lexicon_notice: checked })) {
        toast.success(m.settings_quick_lexicon_notice_updated());
      } else {
        toast.error(m.settings_quick_lexicon_notice_update_failed());
      }
    } finally {
      switchingQuickLexiconNotice = false;
    }
  }

  /** 指令提醒开关经命令落盘后端；失败不乐观更新，开关自动回滚 */
  async function handleDirectiveNoticeChange(checked: boolean): Promise<void> {
    if (checked === showDirectiveNotice || switchingDirectiveNotice) return;
    switchingDirectiveNotice = true;
    try {
      if (await updateConfig({ show_directive_notice: checked })) {
        toast.success(m.settings_directive_notice_updated());
      } else {
        toast.error(m.settings_directive_notice_update_failed());
      }
    } finally {
      switchingDirectiveNotice = false;
    }
  }

  /** 提醒时长滑块拖动中仅本地预览，松手提交时落盘 */
  function handleNoticeDurationChange(value: number): void {
    noticeDurationPreview = value;
  }

  /** 提醒时长松手落盘（秒转毫秒）；失败或结束后清空预览，回落到后端写后值 */
  async function handleNoticeDurationCommit(value: number): Promise<void> {
    if (savingNoticeDuration) return;
    const nextMs = Math.round(value * 1000);
    if (nextMs === quickLexiconNoticeDurationMs) {
      noticeDurationPreview = null;
      return;
    }
    savingNoticeDuration = true;
    try {
      if (await updateConfig({ quick_lexicon_notice_duration_ms: nextMs })) {
        toast.success(m.settings_quick_lexicon_notice_updated());
      } else {
        toast.error(m.settings_quick_lexicon_notice_update_failed());
      }
    } finally {
      noticeDurationPreview = null;
      savingNoticeDuration = false;
    }
  }
</script>

<CardRow
  label={m.settings_recording_indicator_label()}
  description={m.settings_recording_indicator_description()}
>
  {#snippet control()}
    <Switch
      checked={showRecordingIndicator}
      onCheckedChange={handleRecordingIndicatorChange}
      disabled={switchingIndicator}
      aria-label={m.settings_recording_indicator_label()}
    />
  {/snippet}
</CardRow>
<CardRow
  label={m.settings_quick_lexicon_notice_label()}
  description={m.settings_quick_lexicon_notice_description()}
>
  {#snippet control()}
    <Switch
      checked={showQuickLexiconNotice}
      onCheckedChange={handleQuickLexiconNoticeChange}
      disabled={switchingQuickLexiconNotice}
      aria-label={m.settings_quick_lexicon_notice_label()}
    />
  {/snippet}
</CardRow>
<CardRow
  label={m.settings_directive_notice_label()}
  description={m.settings_directive_notice_description()}
>
  {#snippet control()}
    <Switch
      checked={showDirectiveNotice}
      onCheckedChange={handleDirectiveNoticeChange}
      disabled={switchingDirectiveNotice}
      aria-label={m.settings_directive_notice_label()}
    />
  {/snippet}
</CardRow>
{#if showQuickLexiconNotice || showDirectiveNotice}
  <CardRow
    label={m.settings_quick_lexicon_notice_duration_label()}
    description={m.settings_quick_lexicon_notice_duration_description()}
  >
    {#snippet control()}
      <div class="flex w-(--control-column-width) items-center gap-3">
        <Slider
          type="single"
          value={shownNoticeDuration}
          min={NOTICE_DURATION_MIN_S}
          max={NOTICE_DURATION_MAX_S}
          step={NOTICE_DURATION_STEP_S}
          onValueChange={handleNoticeDurationChange}
          onValueCommit={(value) => void handleNoticeDurationCommit(value)}
          disabled={savingNoticeDuration}
          ariaLabel={m.settings_quick_lexicon_notice_duration_label()}
        />
        <!-- 读数与滑块 aria-valuenow 同源，重复播报，故对 AT 隐藏 -->
        <span
          class="w-12 shrink-0 text-right text-sm text-muted-foreground tabular-nums"
          aria-hidden="true"
        >
          {formatNoticeDuration(shownNoticeDuration)}
        </span>
      </div>
    {/snippet}
  </CardRow>
{/if}
