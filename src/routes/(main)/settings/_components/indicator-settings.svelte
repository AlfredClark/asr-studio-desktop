<script lang="ts">
  // 浮窗设置分组：录音浮窗总开关与二级项（浮窗位置/间距/配色/不透明度/圆角/主题/描边）。
  // 零 props，直接读写配置 hook；总开关关闭时隐藏全部二级项。
  import { configValue } from "#libs/hooks/config.svelte";
  import CardSection from "#components/common/card-section.svelte";
  import { m } from "#libs/i18n/paraglide/messages";
  import IndicatorStyleSettings from "./indicator-style-settings.svelte";
  import IndicatorSwitchSettings from "./indicator-switch-settings.svelte";

  /** 三个提醒开关任一开启时展示样式二级项；水合前按默认开启渲染 */
  const showStyleSettings = $derived(
    configValue("show_recording_indicator", true) ||
      configValue("show_quick_lexicon_notice", true) ||
      configValue("show_directive_notice", true),
  );
</script>

<CardSection title={m.settings_indicator_title()} description={m.settings_indicator_description()}>
  <IndicatorSwitchSettings />
  {#if showStyleSettings}
    <IndicatorStyleSettings />
  {/if}
</CardSection>
