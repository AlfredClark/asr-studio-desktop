<script lang="ts">
  // 服务控制面板：三路快捷键录制与快捷词库目标分组。
  import CardRow from "#components/common/card-row.svelte";
  import ShortcutRecordRow from "#components/common/shortcut-record-row.svelte";
  import {
    Select,
    SelectContent,
    SelectItem,
    SelectTrigger,
    SelectValue,
  } from "#components/shadcn-svelte/select";
  import { m } from "#libs/i18n/paraglide/messages";
  import { configValue, updateConfig } from "#libs/hooks/config.svelte";
  import { groupLabel, lexiconState } from "#libs/hooks/lexicon.svelte";
  import { toast } from "#libs/utils/toast";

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
</script>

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
