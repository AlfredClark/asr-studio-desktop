<script lang="ts">
  // 词条表工具栏：标题、批量操作菜单、排序/筛选、新建/批量添加与选择菜单。
  import { Button } from "#components/shadcn-svelte/button";
  import {
    DropdownMenu,
    DropdownMenuContent,
    DropdownMenuItem,
    DropdownMenuSub,
    DropdownMenuSubContent,
    DropdownMenuSubTrigger,
    DropdownMenuTrigger,
  } from "#components/shadcn-svelte/dropdown-menu";
  import {
    Select,
    SelectContent,
    SelectItem,
    SelectTrigger,
    SelectValue,
  } from "#components/shadcn-svelte/select";
  import MenuIcon from "@lucide/svelte/icons/menu";
  import { m } from "#libs/i18n/paraglide/messages";
  import {
    LEXICON_BATCH_ADD_LIMIT,
    entriesOfGroup,
    groupLabel,
    lexiconState,
  } from "#libs/hooks/lexicon.svelte";
  import type { LexiconFilterMode, LexiconSortMode } from "#libs/hooks/lexicon.svelte";

  let {
    groupId,
    batchKey,
    checkedCount,
    copyMoveBusy,
    sortMode,
    filterMode,
    visibleCount,
    baseCount,
    onSortChange,
    onFilterChange,
    onBatchAction,
    onBatchCopy,
    onBatchMove,
    onSelectAllVisible,
    onClearAll,
    onBatchAdd,
    onCreateEntry,
  }: {
    groupId: string;
    batchKey: number;
    checkedCount: number;
    copyMoveBusy: boolean;
    sortMode: LexiconSortMode;
    filterMode: LexiconFilterMode;
    visibleCount: number;
    baseCount: number;
    onSortChange: (value: string) => void;
    onFilterChange: (value: string) => void;
    onBatchAction: (value: string) => void;
    onBatchCopy: (targetGroupId: string) => void;
    onBatchMove: (targetGroupId: string) => void;
    onSelectAllVisible: () => void;
    onClearAll: () => void;
    onBatchAdd: () => void;
    onCreateEntry: () => void;
  } = $props();

  /** 批量复制 / 转移的目标分组：除当前查看分组外的全部分组（含全局组） */
  const copyTargets = $derived(lexiconState.value.groups.filter((group) => group.id !== groupId));

  /** 排序下拉项：添加顺序即后端落盘顺序 */
  const sortItems = $derived([
    { value: "added", label: m.lexicon_sort_added() },
    { value: "pinyin-asc", label: m.lexicon_sort_pinyin_asc() },
    { value: "pinyin-desc", label: m.lexicon_sort_pinyin_desc() },
    { value: "weight-asc", label: m.lexicon_sort_weight_asc() },
    { value: "weight-desc", label: m.lexicon_sort_weight_desc() },
  ]);

  /** 筛选下拉项：按启用状态过滤 */
  const filterItems = $derived([
    { value: "all", label: m.lexicon_filter_all() },
    { value: "enabled", label: m.lexicon_filter_enabled() },
    { value: "disabled", label: m.lexicon_filter_disabled() },
  ]);
</script>

<div class="flex shrink-0 items-center justify-between gap-2">
  <h2 class="text-sm font-medium">{m.lexicon_entries_title()}</h2>
  <div class="flex shrink-0 items-center gap-2">
    {#if checkedCount > 0}
      {#key batchKey}
        <DropdownMenu>
          <DropdownMenuTrigger>
            {#snippet child({ props })}
              <Button
                variant="outline"
                size="sm"
                {...props}
                aria-label={`${m.lexicon_batch_actions()} (${checkedCount})`}
                disabled={copyMoveBusy}
              >
                {m.lexicon_batch_actions()} ({checkedCount})
              </Button>
            {/snippet}
          </DropdownMenuTrigger>
          <DropdownMenuContent align="end" sideOffset={4}>
            <DropdownMenuItem onSelect={() => onBatchAction("delete")}>
              {m.lexicon_batch_delete()}
            </DropdownMenuItem>
            <DropdownMenuItem onSelect={() => onBatchAction("enable")}>
              {m.lexicon_batch_enable()}
            </DropdownMenuItem>
            <DropdownMenuItem onSelect={() => onBatchAction("disable")}>
              {m.lexicon_batch_disable()}
            </DropdownMenuItem>
            <DropdownMenuSub>
              <DropdownMenuSubTrigger disabled={copyTargets.length === 0 || copyMoveBusy}>
                {m.lexicon_batch_copy()}
              </DropdownMenuSubTrigger>
              <DropdownMenuSubContent sideOffset={8}>
                {#each copyTargets as target (target.id)}
                  <DropdownMenuItem disabled={copyMoveBusy} onSelect={() => onBatchCopy(target.id)}>
                    {groupLabel(target)} ({entriesOfGroup(lexiconState.value.entries, target.id)
                      .length})
                  </DropdownMenuItem>
                {/each}
              </DropdownMenuSubContent>
            </DropdownMenuSub>
            <DropdownMenuSub>
              <DropdownMenuSubTrigger disabled={copyTargets.length === 0 || copyMoveBusy}>
                {m.lexicon_batch_move()}
              </DropdownMenuSubTrigger>
              <DropdownMenuSubContent sideOffset={8}>
                {#each copyTargets as target (target.id)}
                  <DropdownMenuItem disabled={copyMoveBusy} onSelect={() => onBatchMove(target.id)}>
                    {groupLabel(target)} ({entriesOfGroup(lexiconState.value.entries, target.id)
                      .length})
                  </DropdownMenuItem>
                {/each}
              </DropdownMenuSubContent>
            </DropdownMenuSub>
          </DropdownMenuContent>
        </DropdownMenu>
      {/key}
    {/if}
    <Select
      type="single"
      value={sortMode}
      items={sortItems}
      onValueChange={(value) => onSortChange(value)}
    >
      <SelectTrigger class="w-(--control-column-width)" aria-label={m.lexicon_sort_label()}>
        <SelectValue placeholder={m.lexicon_sort_label()} />
      </SelectTrigger>
      <SelectContent>
        {#each sortItems as item (item.value)}
          <SelectItem value={item.value}>{item.label}</SelectItem>
        {/each}
      </SelectContent>
    </Select>
    <Select
      type="single"
      value={filterMode}
      items={filterItems}
      onValueChange={(value) => onFilterChange(value)}
    >
      <SelectTrigger class="w-(--control-column-width)" aria-label={m.lexicon_filter_label()}>
        <SelectValue placeholder={m.lexicon_filter_label()} />
      </SelectTrigger>
      <SelectContent>
        {#each filterItems as item (item.value)}
          <SelectItem value={item.value}>{item.label}</SelectItem>
        {/each}
      </SelectContent>
    </Select>
    <Button variant="outline" size="sm" onclick={onBatchAdd}>
      {m.lexicon_batch_add_limited({ limit: LEXICON_BATCH_ADD_LIMIT })}
    </Button>
    <Button size="sm" onclick={onCreateEntry}>
      {m.lexicon_new_entry()}
    </Button>
    <DropdownMenu>
      <DropdownMenuTrigger>
        {#snippet child({ props })}
          <Button
            variant="ghost"
            size="icon-sm"
            {...props}
            aria-label={m.lexicon_selection_menu()}
            title={m.lexicon_selection_menu()}
          >
            <MenuIcon />
          </Button>
        {/snippet}
      </DropdownMenuTrigger>
      <DropdownMenuContent align="end" sideOffset={4}>
        <DropdownMenuItem disabled={visibleCount === 0} onSelect={onSelectAllVisible}>
          {m.lexicon_select_all()}
        </DropdownMenuItem>
        <DropdownMenuItem disabled={baseCount === 0} onSelect={onClearAll}>
          {m.lexicon_clear_all()}
        </DropdownMenuItem>
      </DropdownMenuContent>
    </DropdownMenu>
  </div>
</div>
