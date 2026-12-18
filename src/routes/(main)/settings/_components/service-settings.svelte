<script lang="ts">
  // 服务设置分组：服务模式（内部/本机）与本机外部服务的程序路径、端口、线程数、推理后端，
  // 以及录音指示开关与二级项（浮窗位置/间距/配色/不透明度/圆角/主题/描边）。零 props，直接读写配置 hook；
  // 内部模式只展示模式选择，外部服务四项仅外部模式可见，二级指示项仅开启录音指示时可见。
  import { onDestroy } from "svelte";
  import type {
    IndicatorAccent,
    IndicatorPosition,
    IndicatorShape,
    IndicatorTheme,
    ServiceMode,
    ServiceProvider,
  } from "#libs/commands/types";
  import { configValue, updateConfig } from "#libs/hooks/config.svelte";
  import { Button } from "#components/shadcn-svelte/button";
  import { Input } from "#components/shadcn-svelte/input";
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
  const INDICATOR_MARGIN_MIN = 16;
  const INDICATOR_MARGIN_MAX = 256;
  const INDICATOR_MARGIN_STEP = 4;
  const INDICATOR_MARGIN_DEFAULT = 56;

  /** 悬浮指示背景不透明度范围与默认值：与后端 `cores/config.rs` 的 `INDICATOR_OPACITY_*` 保持同步 */
  const INDICATOR_OPACITY_MIN = 70;
  const INDICATOR_OPACITY_MAX = 100;
  const INDICATOR_OPACITY_STEP = 1;
  const INDICATOR_OPACITY_DEFAULT = 94;

  /** 服务模式候选项：值与后端 `ServiceMode` 落盘标签一一对应 */
  const modeItems: { value: ServiceMode; label: string }[] = [
    { value: "internal", label: m.settings_service_mode_option_internal() },
    { value: "external", label: m.settings_service_mode_option_external() },
  ];

  /** 推理后端候选项：值与后端 `ServiceProvider` 落盘标签一一对应 */
  const providerItems: { value: ServiceProvider; label: string }[] = [
    { value: "cpu", label: m.settings_service_provider_option_cpu() },
    { value: "cuda", label: m.settings_service_provider_option_cuda() },
    { value: "coreml", label: m.settings_service_provider_option_coreml() },
  ];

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
    { value: "dark", label: m.settings_indicator_theme_option_dark() },
    { value: "light", label: m.settings_indicator_theme_option_light() },
    { value: "system", label: m.settings_indicator_theme_option_system() },
  ];

  /** 服务模式以后端配置为真值；水合前按内部服务渲染 */
  const serviceMode = $derived<ServiceMode>(configValue("service_mode", "internal"));
  /** 是否展示外部服务四项：仅本机服务模式可见 */
  const isExternal = $derived(serviceMode === "external");
  /** 推理后端以后端配置为真值；水合前按 CPU 渲染 */
  const provider = $derived<ServiceProvider>(configValue("service_provider", "cpu"));
  /** 录音指示开关以后端配置为真值；水合前按默认开启渲染 */
  const showRecordingIndicator = $derived(configValue("show_recording_indicator", true));
  /** 浮窗位置以后端配置为真值；水合前按默认下方渲染 */
  const indicatorPosition = $derived<IndicatorPosition>(
    configValue("indicator_position", "bottom"),
  );
  /** 浮窗间距以后端配置为真值；水合前按默认 56 渲染 */
  const indicatorMargin = $derived(configValue("indicator_margin", INDICATOR_MARGIN_DEFAULT));
  /** 浮窗配色以后端配置为真值；水合前按默认信号红渲染 */
  const indicatorAccent = $derived<IndicatorAccent>(configValue("indicator_accent", "signal_red"));
  /** 浮窗背景不透明度以后端配置为真值；水合前按默认 94% 渲染 */
  const indicatorOpacity = $derived(configValue("indicator_opacity", INDICATOR_OPACITY_DEFAULT));
  /** 浮窗圆角形态以后端配置为真值；水合前按默认胶囊渲染 */
  const indicatorShape = $derived<IndicatorShape>(configValue("indicator_shape", "pill"));
  /** 浮窗主题以后端配置为真值；水合前按默认深色渲染 */
  const indicatorTheme = $derived<IndicatorTheme>(configValue("indicator_theme", "dark"));
  /** 浮窗描边开关以后端配置为真值；水合前按默认开启渲染 */
  const indicatorBorder = $derived(configValue("indicator_border", true));

  /** 文本/数字输入草稿：输入态本地持有，失焦/回车落盘；`null` 表示跟随后端值 */
  let pathDraft = $state<string | null>(null);
  let portDraft = $state<string | null>(null);
  let threadsDraft = $state<string | null>(null);

  /** 各开关落盘进行中时禁用对应控件，避免重复提交 */
  let switchingIndicator = $state(false);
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

  /** 服务模式经命令落盘后端；失败不乐观更新，下拉自动回滚 */
  // `bits-ui` 给 `string`，经 `modeItems` 收窄为 `ServiceMode` 后才提交，无类型断言
  async function handleModeChange(value: string): Promise<void> {
    const mode = modeItems.find((item) => item.value === value)?.value;
    if (!mode || mode === serviceMode) return;
    if (await updateConfig({ service_mode: mode })) {
      toast.success(m.settings_service_updated());
    } else {
      toast.error(m.settings_service_update_failed());
    }
  }

  /** 推理后端经命令落盘后端；失败不乐观更新，下拉自动回滚 */
  async function handleProviderChange(value: string): Promise<void> {
    const next = providerItems.find((item) => item.value === value)?.value;
    if (!next || next === provider) return;
    if (await updateConfig({ service_provider: next })) {
      toast.success(m.settings_service_updated());
    } else {
      toast.error(m.settings_service_update_failed());
    }
  }

  /** 服务程序路径经文件选择器落盘后端；取消选择静默返回 */
  async function handleBrowseServerPath(): Promise<void> {
    let selected: string | string[] | null;
    try {
      const { open } = await import("@tauri-apps/plugin-dialog");
      selected = await open({ directory: false, multiple: false });
    } catch {
      toast.error(m.settings_service_server_path_pick_failed());
      return;
    }
    if (typeof selected !== "string") return;
    if (await updateConfig({ service_server_path: selected })) {
      pathDraft = null;
      toast.success(m.settings_service_updated());
    } else {
      toast.error(m.settings_service_update_failed());
    }
  }

  /** 服务程序路径经命令落盘后端（后端 trim 入库）；失败保留草稿，输入框不回滚 */
  async function handleServerPathSave(): Promise<void> {
    const raw = pathDraft;
    if (raw == null) return;
    if (await updateConfig({ service_server_path: raw })) {
      pathDraft = null;
      toast.success(m.settings_service_updated());
    } else {
      toast.error(m.settings_service_update_failed());
    }
  }

  /** 服务端口经命令落盘后端；非法输入提示并保留草稿 */
  async function handlePortSave(): Promise<void> {
    const raw = portDraft;
    if (raw == null) return;
    const port = Number.parseInt(raw, 10);
    if (!Number.isInteger(port) || port < 1 || port > 65535) {
      toast.error(m.settings_service_port_invalid());
      return;
    }
    if (await updateConfig({ service_port: port })) {
      portDraft = null;
      toast.success(m.settings_service_updated());
    } else {
      toast.error(m.settings_service_update_failed());
    }
  }

  /** 线程数经命令落盘后端（`0` 表示自动）；非法输入提示并保留草稿 */
  async function handleThreadsSave(): Promise<void> {
    const raw = threadsDraft;
    if (raw == null) return;
    const threads = Number.parseInt(raw, 10);
    if (!Number.isInteger(threads) || threads < 0) {
      toast.error(m.settings_service_threads_invalid());
      return;
    }
    if (await updateConfig({ service_threads: threads })) {
      threadsDraft = null;
      toast.success(m.settings_service_updated());
    } else {
      toast.error(m.settings_service_update_failed());
    }
  }

  /** 录音指示开关经命令落盘后端，即时控制悬浮窗与兜底；失败不乐观更新，开关自动回滚。 */
  async function handleRecordingIndicatorChange(checked: boolean): Promise<void> {
    if (checked === showRecordingIndicator || switchingIndicator) return;
    switchingIndicator = true;
    try {
      if (await updateConfig({ show_recording_indicator: checked })) {
        toast.success(m.settings_service_updated());
      } else {
        toast.error(m.settings_service_update_failed());
      }
    } finally {
      switchingIndicator = false;
    }
  }

  /** 浮窗位置经命令落盘后端；失败不乐观更新，下拉自动回滚 */
  async function handleIndicatorPositionChange(value: string): Promise<void> {
    const next = positionItems.find((item) => item.value === value)?.value;
    if (!next || next === indicatorPosition || switchingIndicatorPosition) return;
    switchingIndicatorPosition = true;
    try {
      if (await updateConfig({ indicator_position: next })) {
        toast.success(m.settings_service_updated());
      } else {
        toast.error(m.settings_service_update_failed());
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
        toast.success(m.settings_service_updated());
      } else {
        toast.error(m.settings_service_update_failed());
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
        toast.success(m.settings_service_updated());
      } else {
        toast.error(m.settings_service_update_failed());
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
        toast.success(m.settings_service_updated());
      } else {
        toast.error(m.settings_service_update_failed());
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
        toast.success(m.settings_service_updated());
      } else {
        toast.error(m.settings_service_update_failed());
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
        toast.success(m.settings_service_updated());
      } else {
        toast.error(m.settings_service_update_failed());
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
        toast.success(m.settings_service_updated());
      } else {
        toast.error(m.settings_service_update_failed());
      }
    } finally {
      marginPreview = null;
      savingIndicatorMargin = false;
    }
  }

  /** 切页销毁时刷一次草稿：用户输一半直接点左侧导航，失焦落盘不会触发 */
  onDestroy(() => {
    if (pathDraft != null) void handleServerPathSave();
    if (portDraft != null) void handlePortSave();
    if (threadsDraft != null) void handleThreadsSave();
  });
</script>

<CardSection title={m.settings_service_title()} description={m.settings_service_description()}>
  <CardRow
    label={m.settings_service_mode_label()}
    description={m.settings_service_mode_description()}
  >
    {#snippet control()}
      <Select
        type="single"
        value={serviceMode}
        items={modeItems}
        onValueChange={(value) => void handleModeChange(value)}
      >
        <SelectTrigger
          class="w-(--control-column-width)"
          aria-label={m.settings_service_mode_label()}
        >
          <SelectValue />
        </SelectTrigger>
        <SelectContent>
          <SelectItem value="internal">{m.settings_service_mode_option_internal()}</SelectItem>
          <SelectItem value="external">{m.settings_service_mode_option_external()}</SelectItem>
        </SelectContent>
      </Select>
    {/snippet}
  </CardRow>
  {#if isExternal}
    <div>
      <CardRow
        label={m.settings_service_server_path_label()}
        description={m.settings_service_server_path_description()}
      />
      <div class="flex items-center gap-2 pb-3">
        <Input
          value={pathDraft ?? configValue("service_server_path", "")}
          placeholder={m.settings_service_server_path_placeholder()}
          aria-label={m.settings_service_server_path_label()}
          class="min-w-0 flex-1"
          oninput={(event) => (pathDraft = event.currentTarget.value)}
          onblur={() => void handleServerPathSave()}
          onkeydown={(event) => {
            if (event.key === "Enter") event.currentTarget.blur();
          }}
        />
        <Button
          variant="outline"
          size="sm"
          class="shrink-0"
          onclick={() => void handleBrowseServerPath()}
        >
          {m.settings_service_server_path_browse()}
        </Button>
      </div>
    </div>
    <CardRow
      label={m.settings_service_port_label()}
      description={m.settings_service_port_description()}
    >
      {#snippet control()}
        <Input
          type="number"
          value={portDraft ?? String(configValue("service_port", 6006))}
          aria-label={m.settings_service_port_label()}
          class="w-(--control-column-width)"
          min={1}
          max={65535}
          oninput={(event) => (portDraft = event.currentTarget.value)}
          onblur={() => void handlePortSave()}
          onkeydown={(event) => {
            if (event.key === "Enter") event.currentTarget.blur();
          }}
        />
      {/snippet}
    </CardRow>
    <CardRow
      label={m.settings_service_threads_label()}
      description={m.settings_service_threads_description()}
    >
      {#snippet control()}
        <Input
          type="number"
          value={threadsDraft ?? String(configValue("service_threads", 0))}
          aria-label={m.settings_service_threads_label()}
          class="w-(--control-column-width)"
          min={0}
          oninput={(event) => (threadsDraft = event.currentTarget.value)}
          onblur={() => void handleThreadsSave()}
          onkeydown={(event) => {
            if (event.key === "Enter") event.currentTarget.blur();
          }}
        />
      {/snippet}
    </CardRow>
    <CardRow
      label={m.settings_service_provider_label()}
      description={m.settings_service_provider_description()}
    >
      {#snippet control()}
        <Select
          type="single"
          value={provider}
          items={providerItems}
          onValueChange={(value) => void handleProviderChange(value)}
        >
          <SelectTrigger
            class="w-(--control-column-width)"
            aria-label={m.settings_service_provider_label()}
          >
            <SelectValue />
          </SelectTrigger>
          <SelectContent>
            <SelectItem value="cpu">{m.settings_service_provider_option_cpu()}</SelectItem>
            <SelectItem value="cuda">{m.settings_service_provider_option_cuda()}</SelectItem>
            <SelectItem value="coreml">{m.settings_service_provider_option_coreml()}</SelectItem>
          </SelectContent>
        </Select>
      {/snippet}
    </CardRow>
  {/if}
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
  {#if showRecordingIndicator}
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
            <SelectItem value="dark">{m.settings_indicator_theme_option_dark()}</SelectItem>
            <SelectItem value="light">{m.settings_indicator_theme_option_light()}</SelectItem>
            <SelectItem value="system">{m.settings_indicator_theme_option_system()}</SelectItem>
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
