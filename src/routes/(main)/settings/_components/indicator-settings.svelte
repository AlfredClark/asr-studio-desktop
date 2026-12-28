<script lang="ts">
  // 浮窗设置分组：录音浮窗总开关与二级项（浮窗位置/间距/配色/不透明度/圆角/主题/描边）。
  // 零 props，直接读写配置 hook；总开关关闭时隐藏全部二级项。
  import type {
    IndicatorAccent,
    IndicatorPosition,
    IndicatorShape,
    IndicatorTheme,
  } from "#libs/commands/types";
  import { configValue, updateConfig } from "#libs/hooks/config.svelte";
  import { Slider } from "#components/shadcn-svelte/slider";
  import { Switch } from "#components/shadcn-svelte/switch";
  import CardRow from "#components/common/card-row.svelte";
  import CardSection from "#components/common/card-section.svelte";
  import {
    Select,
    SelectContent,
    SelectItem,
    SelectTrigger,
    SelectValue,
  } from "#components/shadcn-svelte/select";
  import { m } from "#libs/i18n/paraglide/messages";
  import { toast } from "#libs/utils/toast";

  /** 悬浮指示间距范围与步进：与后端 `cores/config.rs` 的 `INDICATOR_MARGIN_*` 保持同步 */
  const INDICATOR_MARGIN_MIN = 0;
  const INDICATOR_MARGIN_MAX = 256;
  const INDICATOR_MARGIN_STEP = 16;
  const INDICATOR_MARGIN_DEFAULT = 64;

  /** 悬浮指示背景不透明度范围与默认值：与后端 `cores/config.rs` 的 `INDICATOR_OPACITY_*` 保持同步 */
  const INDICATOR_OPACITY_MIN = 25;
  const INDICATOR_OPACITY_MAX = 100;
  const INDICATOR_OPACITY_STEP = 5;
  const INDICATOR_OPACITY_DEFAULT = 75;

  /** 收录提醒时长范围、步长与默认值：与后端 `cores/config.rs` 的 `QUICK_LEXICON_NOTICE_MS_*` 保持同步 */
  const NOTICE_DURATION_MIN_S = 1;
  const NOTICE_DURATION_MAX_S = 3;
  const NOTICE_DURATION_STEP_S = 0.5;
  const NOTICE_DURATION_DEFAULT_MS = 2000;

  /** 浮窗位置候选项：值与后端 `IndicatorPosition` 落盘标签一一对应 */
  const positionItems: { value: IndicatorPosition; label: string }[] = [
    { value: "top", label: m.settings_indicator_position_option_top() },
    { value: "bottom", label: m.settings_indicator_position_option_bottom() },
  ];

  /** 浮窗配色候选项：值与后端 `IndicatorAccent` 落盘标签一一对应 */
  const accentItems: { value: IndicatorAccent; label: string }[] = [
    { value: "signal_red", label: m.settings_indicator_accent_option_signal_red() },
    { value: "amber", label: m.settings_indicator_accent_option_amber() },
    { value: "sky", label: m.settings_indicator_accent_option_sky() },
    { value: "emerald", label: m.settings_indicator_accent_option_emerald() },
    { value: "violet", label: m.settings_indicator_accent_option_violet() },
  ];

  /** 圆角形态候选项：值与后端 `IndicatorShape` 落盘标签一一对应 */
  const shapeItems: { value: IndicatorShape; label: string }[] = [
    { value: "pill", label: m.settings_indicator_shape_option_pill() },
    { value: "rounded", label: m.settings_indicator_shape_option_rounded() },
    { value: "square", label: m.settings_indicator_shape_option_square() },
  ];

  /** 浮窗主题候选项：值与后端 `IndicatorTheme` 落盘标签一一对应 */
  const themeItems: { value: IndicatorTheme; label: string }[] = [
    { value: "system", label: m.settings_indicator_theme_option_system() },
    { value: "dark", label: m.settings_indicator_theme_option_dark() },
    { value: "light", label: m.settings_indicator_theme_option_light() },
  ];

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
  /** 浮窗位置以后端配置为真值；水合前按默认下方渲染 */
  const indicatorPosition = $derived<IndicatorPosition>(
    configValue("indicator_position", "bottom"),
  );
  /** 浮窗间距以后端配置为真值；水合前按默认 64 渲染 */
  const indicatorMargin = $derived(configValue("indicator_margin", INDICATOR_MARGIN_DEFAULT));
  /** 浮窗配色以后端配置为真值；水合前按默认信号红渲染 */
  const indicatorAccent = $derived<IndicatorAccent>(configValue("indicator_accent", "signal_red"));
  /** 浮窗背景不透明度以后端配置为真值；水合前按默认 75% 渲染 */
  const indicatorOpacity = $derived(configValue("indicator_opacity", INDICATOR_OPACITY_DEFAULT));
  /** 浮窗圆角形态以后端配置为真值；水合前按默认胶囊渲染 */
  const indicatorShape = $derived<IndicatorShape>(configValue("indicator_shape", "pill"));
  /** 浮窗主题以后端配置为真值；水合前按默认深色渲染 */
  const indicatorTheme = $derived<IndicatorTheme>(configValue("indicator_theme", "dark"));
  /** 浮窗描边开关以后端配置为真值；水合前按默认开启渲染 */
  const indicatorBorder = $derived(configValue("indicator_border", true));

  /** 各控件落盘进行中时禁用对应控件，避免重复提交 */
  let switchingIndicator = $state(false);
  let switchingQuickLexiconNotice = $state(false);
  let switchingDirectiveNotice = $state(false);
  let savingNoticeDuration = $state(false);
  /** 提醒时长滑块拖动中的本地预览值；`null` 表示跟随后端值 */
  let noticeDurationPreview = $state<number | null>(null);
  const shownNoticeDuration = $derived(noticeDurationPreview ?? noticeDuration);
  let switchingIndicatorPosition = $state(false);
  let savingIndicatorMargin = $state(false);
  let switchingIndicatorAccent = $state(false);
  let savingIndicatorOpacity = $state(false);
  let switchingIndicatorShape = $state(false);
  let switchingIndicatorTheme = $state(false);
  let switchingIndicatorBorder = $state(false);
  /** 间距滑块拖动中的本地预览值；`null` 表示跟随后端值 */
  let marginPreview = $state<number | null>(null);
  const shownIndicatorMargin = $derived(marginPreview ?? indicatorMargin);
  /** 不透明度滑块拖动中的本地预览值；`null` 表示跟随后端值 */
  let opacityPreview = $state<number | null>(null);
  const shownIndicatorOpacity = $derived(opacityPreview ?? indicatorOpacity);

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

  /** 提醒时长读数：整数秒不带小数，半秒档保留一位 */
  function formatNoticeDuration(seconds: number): string {
    return Number.isInteger(seconds) ? `${seconds} s` : `${seconds.toFixed(1)} s`;
  }

  /** 浮窗位置经命令落盘后端；失败不乐观更新，下拉自动回滚 */
  async function handleIndicatorPositionChange(value: string): Promise<void> {
    const next = positionItems.find((item) => item.value === value)?.value;
    if (!next || next === indicatorPosition || switchingIndicatorPosition) return;
    switchingIndicatorPosition = true;
    try {
      if (await updateConfig({ indicator_position: next })) {
        toast.success(m.settings_indicator_updated());
      } else {
        toast.error(m.settings_indicator_update_failed());
      }
    } finally {
      switchingIndicatorPosition = false;
    }
  }

  /** 浮窗配色经命令落盘后端；失败不乐观更新，下拉自动回滚 */
  async function handleIndicatorAccentChange(value: string): Promise<void> {
    const next = accentItems.find((item) => item.value === value)?.value;
    if (!next || next === indicatorAccent || switchingIndicatorAccent) return;
    switchingIndicatorAccent = true;
    try {
      if (await updateConfig({ indicator_accent: next })) {
        toast.success(m.settings_indicator_updated());
      } else {
        toast.error(m.settings_indicator_update_failed());
      }
    } finally {
      switchingIndicatorAccent = false;
    }
  }

  /** 圆角形态经命令落盘后端；失败不乐观更新，下拉自动回滚 */
  async function handleIndicatorShapeChange(value: string): Promise<void> {
    const next = shapeItems.find((item) => item.value === value)?.value;
    if (!next || next === indicatorShape || switchingIndicatorShape) return;
    switchingIndicatorShape = true;
    try {
      if (await updateConfig({ indicator_shape: next })) {
        toast.success(m.settings_indicator_updated());
      } else {
        toast.error(m.settings_indicator_update_failed());
      }
    } finally {
      switchingIndicatorShape = false;
    }
  }

  /** 浮窗主题经命令落盘后端；失败不乐观更新，下拉自动回滚 */
  async function handleIndicatorThemeChange(value: string): Promise<void> {
    const next = themeItems.find((item) => item.value === value)?.value;
    if (!next || next === indicatorTheme || switchingIndicatorTheme) return;
    switchingIndicatorTheme = true;
    try {
      if (await updateConfig({ indicator_theme: next })) {
        toast.success(m.settings_indicator_updated());
      } else {
        toast.error(m.settings_indicator_update_failed());
      }
    } finally {
      switchingIndicatorTheme = false;
    }
  }

  /** 浮窗描边开关经命令落盘后端，即时控制悬浮窗边框；失败不乐观更新，开关自动回滚 */
  async function handleIndicatorBorderChange(checked: boolean): Promise<void> {
    if (checked === indicatorBorder || switchingIndicatorBorder) return;
    switchingIndicatorBorder = true;
    try {
      if (await updateConfig({ indicator_border: checked })) {
        toast.success(m.settings_indicator_updated());
      } else {
        toast.error(m.settings_indicator_update_failed());
      }
    } finally {
      switchingIndicatorBorder = false;
    }
  }

  /** 不透明度滑块拖动中仅本地预览，松手提交时落盘 */
  function handleIndicatorOpacityChange(value: number): void {
    opacityPreview = value;
  }

  /** 不透明度松手落盘；失败或结束后清空预览，回落到后端写后值 */
  async function handleIndicatorOpacityCommit(value: number): Promise<void> {
    if (savingIndicatorOpacity) return;
    if (value === indicatorOpacity) {
      opacityPreview = null;
      return;
    }
    savingIndicatorOpacity = true;
    try {
      if (await updateConfig({ indicator_opacity: value })) {
        toast.success(m.settings_indicator_updated());
      } else {
        toast.error(m.settings_indicator_update_failed());
      }
    } finally {
      opacityPreview = null;
      savingIndicatorOpacity = false;
    }
  }

  /** 间距滑块拖动中仅本地预览，松手提交时落盘 */
  function handleIndicatorMarginChange(value: number): void {
    marginPreview = value;
  }

  /** 间距松手落盘；失败或结束后清空预览，回落到后端写后值 */
  async function handleIndicatorMarginCommit(value: number): Promise<void> {
    if (savingIndicatorMargin) return;
    if (value === indicatorMargin) {
      marginPreview = null;
      return;
    }
    savingIndicatorMargin = true;
    try {
      if (await updateConfig({ indicator_margin: value })) {
        toast.success(m.settings_indicator_updated());
      } else {
        toast.error(m.settings_indicator_update_failed());
      }
    } finally {
      marginPreview = null;
      savingIndicatorMargin = false;
    }
  }
</script>

<CardSection title={m.settings_indicator_title()} description={m.settings_indicator_description()}>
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
  {#if showRecordingIndicator || showQuickLexiconNotice || showDirectiveNotice}
    <CardRow
      label={m.settings_indicator_position_label()}
      description={m.settings_indicator_position_description()}
    >
      {#snippet control()}
        <Select
          type="single"
          value={indicatorPosition}
          items={positionItems}
          onValueChange={(value) => void handleIndicatorPositionChange(value)}
          disabled={switchingIndicatorPosition}
        >
          <SelectTrigger
            class="w-(--control-column-width)"
            aria-label={m.settings_indicator_position_label()}
          >
            <SelectValue />
          </SelectTrigger>
          <SelectContent>
            <SelectItem value="top">{m.settings_indicator_position_option_top()}</SelectItem>
            <SelectItem value="bottom">
              {m.settings_indicator_position_option_bottom()}
            </SelectItem>
          </SelectContent>
        </Select>
      {/snippet}
    </CardRow>
    <CardRow
      label={m.settings_indicator_margin_label()}
      description={m.settings_indicator_margin_description()}
    >
      {#snippet control()}
        <div class="flex w-(--control-column-width) items-center gap-3">
          <Slider
            type="single"
            value={shownIndicatorMargin}
            min={INDICATOR_MARGIN_MIN}
            max={INDICATOR_MARGIN_MAX}
            step={INDICATOR_MARGIN_STEP}
            onValueChange={handleIndicatorMarginChange}
            onValueCommit={(value) => void handleIndicatorMarginCommit(value)}
            disabled={savingIndicatorMargin}
            ariaLabel={m.settings_indicator_margin_label()}
          />
          <!-- 读数与滑块 aria-valuenow 同源，重复播报，故对 AT 隐藏 -->
          <span
            class="w-12 shrink-0 text-right text-sm text-muted-foreground tabular-nums"
            aria-hidden="true"
          >
            {shownIndicatorMargin} px
          </span>
        </div>
      {/snippet}
    </CardRow>
    <CardRow
      label={m.settings_indicator_accent_label()}
      description={m.settings_indicator_accent_description()}
    >
      {#snippet control()}
        <Select
          type="single"
          value={indicatorAccent}
          items={accentItems}
          onValueChange={(value) => void handleIndicatorAccentChange(value)}
          disabled={switchingIndicatorAccent}
        >
          <SelectTrigger
            class="w-(--control-column-width)"
            aria-label={m.settings_indicator_accent_label()}
          >
            <SelectValue />
          </SelectTrigger>
          <SelectContent>
            <SelectItem value="signal_red">
              {m.settings_indicator_accent_option_signal_red()}
            </SelectItem>
            <SelectItem value="amber">
              {m.settings_indicator_accent_option_amber()}
            </SelectItem>
            <SelectItem value="sky">{m.settings_indicator_accent_option_sky()}</SelectItem>
            <SelectItem value="emerald">
              {m.settings_indicator_accent_option_emerald()}
            </SelectItem>
            <SelectItem value="violet">
              {m.settings_indicator_accent_option_violet()}
            </SelectItem>
          </SelectContent>
        </Select>
      {/snippet}
    </CardRow>
    <CardRow
      label={m.settings_indicator_opacity_label()}
      description={m.settings_indicator_opacity_description()}
    >
      {#snippet control()}
        <div class="flex w-(--control-column-width) items-center gap-3">
          <Slider
            type="single"
            value={shownIndicatorOpacity}
            min={INDICATOR_OPACITY_MIN}
            max={INDICATOR_OPACITY_MAX}
            step={INDICATOR_OPACITY_STEP}
            onValueChange={handleIndicatorOpacityChange}
            onValueCommit={(value) => void handleIndicatorOpacityCommit(value)}
            disabled={savingIndicatorOpacity}
            ariaLabel={m.settings_indicator_opacity_label()}
          />
          <!-- 读数与滑块 aria-valuenow 同源，重复播报，故对 AT 隐藏 -->
          <span
            class="w-12 shrink-0 text-right text-sm text-muted-foreground tabular-nums"
            aria-hidden="true"
          >
            {shownIndicatorOpacity}%
          </span>
        </div>
      {/snippet}
    </CardRow>
    <CardRow
      label={m.settings_indicator_shape_label()}
      description={m.settings_indicator_shape_description()}
    >
      {#snippet control()}
        <Select
          type="single"
          value={indicatorShape}
          items={shapeItems}
          onValueChange={(value) => void handleIndicatorShapeChange(value)}
          disabled={switchingIndicatorShape}
        >
          <SelectTrigger
            class="w-(--control-column-width)"
            aria-label={m.settings_indicator_shape_label()}
          >
            <SelectValue />
          </SelectTrigger>
          <SelectContent>
            <SelectItem value="pill">{m.settings_indicator_shape_option_pill()}</SelectItem>
            <SelectItem value="rounded">
              {m.settings_indicator_shape_option_rounded()}
            </SelectItem>
            <SelectItem value="square">
              {m.settings_indicator_shape_option_square()}
            </SelectItem>
          </SelectContent>
        </Select>
      {/snippet}
    </CardRow>
    <CardRow
      label={m.settings_indicator_theme_label()}
      description={m.settings_indicator_theme_description()}
    >
      {#snippet control()}
        <Select
          type="single"
          value={indicatorTheme}
          items={themeItems}
          onValueChange={(value) => void handleIndicatorThemeChange(value)}
          disabled={switchingIndicatorTheme}
        >
          <SelectTrigger
            class="w-(--control-column-width)"
            aria-label={m.settings_indicator_theme_label()}
          >
            <SelectValue />
          </SelectTrigger>
          <SelectContent>
            <SelectItem value="system">{m.settings_indicator_theme_option_system()}</SelectItem>
            <SelectItem value="dark">{m.settings_indicator_theme_option_dark()}</SelectItem>
            <SelectItem value="light">{m.settings_indicator_theme_option_light()}</SelectItem>
          </SelectContent>
        </Select>
      {/snippet}
    </CardRow>
    <CardRow
      label={m.settings_indicator_border_label()}
      description={m.settings_indicator_border_description()}
    >
      {#snippet control()}
        <Switch
          checked={indicatorBorder}
          onCheckedChange={handleIndicatorBorderChange}
          disabled={switchingIndicatorBorder}
          aria-label={m.settings_indicator_border_label()}
        />
      {/snippet}
    </CardRow>
  {/if}
</CardSection>
