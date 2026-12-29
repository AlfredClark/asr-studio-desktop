<script lang="ts">
  // 词条表单行：勾选、文本/拼音、权重、启用开关与编辑/删除入口。
  import { Badge } from "#components/shadcn-svelte/badge";
  import { Button } from "#components/shadcn-svelte/button";
  import { Checkbox } from "#components/shadcn-svelte/checkbox";
  import { Switch } from "#components/shadcn-svelte/switch";
  import PencilIcon from "@lucide/svelte/icons/pencil";
  import TrashIcon from "@lucide/svelte/icons/trash-2";
  import { m } from "#libs/i18n/paraglide/messages";
  import type { LexiconEntry } from "#libs/commands/types";
  import { updateLexiconEntry } from "#libs/hooks/lexicon.svelte";

  let {
    entry,
    selected,
    onToggleCheck,
    onEdit,
    onDelete,
  }: {
    entry: LexiconEntry;
    selected: boolean;
    onToggleCheck: (id: string) => void;
    onEdit: (entry: LexiconEntry) => void;
    onDelete: (entry: LexiconEntry) => void;
  } = $props();
</script>

<div class="flex items-center gap-2 rounded-lg bg-muted/50 px-2.5 py-2">
  <Checkbox
    checked={selected}
    onCheckedChange={() => onToggleCheck(entry.id)}
    aria-label={entry.text}
  />
  <p class="min-w-0 flex-1 cursor-text truncate text-sm select-text">
    <span class="font-medium">{entry.text}</span>
    <span class="text-muted-foreground"> [{entry.pinyin}]</span>
  </p>
  <Badge
    variant={entry.weight > 0 ? "default" : entry.weight < 0 ? "destructive" : "secondary"}
    class="tabular-nums"
    title={m.lexicon_entry_weight()}
  >
    {entry.weight}
  </Badge>
  <Switch
    checked={entry.enabled}
    onCheckedChange={(checked) =>
      void updateLexiconEntry(
        entry.id,
        { enabled: checked },
        checked ? m.lexicon_entry_enable_done() : m.lexicon_entry_disable_done(),
      )}
    aria-label={`${entry.text} - ${m.lexicon_entry_enabled()}`}
  />
  <Button
    variant="ghost"
    size="icon-sm"
    onclick={() => onEdit(entry)}
    aria-label={`${entry.text} - ${m.lexicon_edit()}`}
    title={`${entry.text} - ${m.lexicon_edit()}`}
  >
    <PencilIcon />
  </Button>
  <Button
    variant="ghost"
    size="icon-sm"
    onclick={() => onDelete(entry)}
    aria-label={`${entry.text} - ${m.lexicon_delete()}`}
    title={`${entry.text} - ${m.lexicon_delete()}`}
  >
    <TrashIcon />
  </Button>
</div>
