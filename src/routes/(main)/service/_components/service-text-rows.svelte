<script lang="ts">
  // 服务控制面板：数字转换、句末标点与拼音纠正设置及弹窗；句末标点草稿销毁时落盘。
  import { onDestroy } from "svelte";
  import CardRow from "#components/common/card-row.svelte";
  import { Button } from "#components/shadcn-svelte/button";
  import { Input } from "#components/shadcn-svelte/input";
  import {
    Select,
    SelectContent,
    SelectItem,
    SelectTrigger,
    SelectValue,
  } from "#components/shadcn-svelte/select";
  import { m } from "#libs/i18n/paraglide/messages";
  import { configValue, updateConfig } from "#libs/hooks/config.svelte";
  import type { NumberConversion } from "#libs/commands/types";
  import { toast } from "#libs/utils/toast";
  import PinyinCorrectionDialog from "./pinyin-correction-dialog.svelte";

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
<CardRow label={m.settings_strip_punct_label()} description={m.settings_strip_punct_description()}>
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

<PinyinCorrectionDialog bind:open={pinyinDialogOpen} />
