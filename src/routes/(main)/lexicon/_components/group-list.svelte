<script lang="ts">
  // 词库分组列表（左栏）：分组选择/计数/徽标、启用开关、重命名弹窗、
  // 更多菜单（导出/删除）、底部新建与导入、上移/下移与批量走调整模式；删组确认框自带。
  // 选中态由页传入（选中不存在回落逻辑在页），弹窗开关全在内部。
  import { ScrollArea } from "#components/shadcn-svelte/scroll-area";
  import { Badge } from "#components/shadcn-svelte/badge";
  import { Button } from "#components/shadcn-svelte/button";
  import { Checkbox } from "#components/shadcn-svelte/checkbox";
  import {
    DropdownMenu,
    DropdownMenuContent,
    DropdownMenuItem,
    DropdownMenuTrigger,
  } from "#components/shadcn-svelte/dropdown-menu";
  import { Switch } from "#components/shadcn-svelte/switch";
  import ChevronDownIcon from "@lucide/svelte/icons/chevron-down";
  import ChevronUpIcon from "@lucide/svelte/icons/chevron-up";
  import EllipsisIcon from "@lucide/svelte/icons/ellipsis";
  import ConfirmDialog from "#components/common/confirm-dialog.svelte";
  import GroupEditorDialog from "./group-editor-dialog.svelte";
  import type { LexiconGroup } from "#libs/commands/types";
  import { m } from "#libs/i18n/paraglide/messages";
  import { cn } from "#libs/utils/shadcn-svelte";
  import {
    batchDeleteLexiconGroups,
    batchSetLexiconGroupsEnabled,
    deleteLexiconGroup,
    entriesOfGroup,
    exportLexiconGroup,
    groupLabel,
    importLexiconGroup,
    lexiconState,
    moveLexiconGroup,
    setLexiconGroupEnabled,
  } from "#libs/hooks/lexicon.svelte";

  /** 当前选中的分组 id（页算好的有效值）与选中回调（含导入成功后切换） */
  let { selectedId, onSelect }: { selectedId: string; onSelect: (id: string | null) => void } =
    $props();

  /** 生效中的用户分组 id 集合 */
  const activeIds = $derived(lexiconState.value.active_group_ids);

  /** 是否启用 */
  function isActive(id: string): boolean {
    return activeIds.includes(id);
  }

  /** 编辑弹窗开关与目标：`editing == null` 即新建 */
  let editorOpen = $state(false);
  let editing = $state<LexiconGroup | null>(null);

  /** 删除确认弹窗开关与待删 id 列表：单删为单个元素，批量为勾选快照 */
  let confirmDeleteGroup = $state(false);
  let deletingGroupIds = $state<string[]>([]);

  /** 调整模式：行首复选框 + 上移/下移，隐藏开关/重命名/更多 */
  let adjusting = $state(false);

  /** 调整模式下的勾选 id：全局组不可勾选，只放会话内存 */
  let checkedIds = $state<string[]>([]);

  /** 批量操作进行中：期间禁用批量菜单，避免并发请求 */
  let batching = $state(false);

  /** 可勾选分组：排除恒置顶的全局组；全选/计数口径 */
  const checkableGroups = $derived(lexiconState.value.groups.filter((group) => !group.is_global));

  /** 全选态：工具行复选框的三态来源 */
  const allChecked = $derived(
    checkableGroups.length > 0 && checkedIds.length === checkableGroups.length,
  );

  /** 半选态：有勾选但未全选，且批量按钮的显隐依据 */
  const someChecked = $derived(checkedIds.length > 0);

  // 勾选兜底：剔除已不存在的 id（删除 / 刷新后）
  $effect(() => {
    const ids = new Set(checkableGroups.map((group) => group.id));
    const pruned = checkedIds.filter((id) => ids.has(id));
    if (pruned.length !== checkedIds.length) checkedIds = pruned;
  });

  /** 进入调整模式：清空勾选并关闭编辑弹窗 */
  function enterAdjust(): void {
    editorOpen = false;
    editing = null;
    checkedIds = [];
    adjusting = true;
  }

  /** 退出调整模式：清空勾选 */
  function exitAdjust(): void {
    adjusting = false;
    checkedIds = [];
  }

  /** 全选切换：半选态点击变为全选 */
  function toggleAll(): void {
    checkedIds = allChecked ? [] : checkableGroups.map((group) => group.id);
  }

  /** 单行勾选切换 */
  function toggleCheck(id: string): void {
    checkedIds = checkedIds.includes(id)
      ? checkedIds.filter((checked) => checked !== id)
      : [...checkedIds, id];
  }

  /** 批量启用 / 禁用选中：一次写生效集，完成后留在调整模式 */
  async function handleBatchEnable(enabled: boolean): Promise<void> {
    if (batching || checkedIds.length === 0) return;
    batching = true;
    try {
      await batchSetLexiconGroupsEnabled(checkedIds, enabled);
    } finally {
      batching = false;
    }
  }

  /** 批量删除：快照勾选后走二次确认 */
  function openBatchDelete(): void {
    if (checkedIds.length === 0) return;
    deletingGroupIds = [...checkedIds];
    confirmDeleteGroup = true;
  }

  /** 打开新建弹窗 */
  function openCreate(): void {
    editing = null;
    editorOpen = true;
  }

  /** 打开重命名弹窗：回填当前分组 */
  function openRename(group: LexiconGroup): void {
    editing = group;
    editorOpen = true;
  }

  /** 导入分组：成功后切到新分组查看 */
  async function handleImportGroup(): Promise<void> {
    const summary = await importLexiconGroup();
    if (summary != null) onSelect(summary.id);
  }
</script>

<div class="flex h-full flex-col gap-2 p-4">
  <div class="flex shrink-0 items-baseline justify-between gap-2">
    <h2 class="text-sm font-medium">{m.lexicon_groups_title()}</h2>
    <span class="text-xs text-muted-foreground tabular-nums">
      {m.lexicon_groups_count({ count: lexiconState.value.groups.length })}
    </span>
  </div>
  <p class="shrink-0 text-xs text-muted-foreground">{m.lexicon_global_hint()}</p>
  <div class="flex shrink-0 items-center justify-between gap-2">
    {#if adjusting}
      <div class="flex min-w-0 items-center gap-2">
        <Checkbox
          checked={allChecked}
          indeterminate={someChecked && !allChecked}
          onCheckedChange={toggleAll}
          disabled={checkableGroups.length === 0}
          aria-label={m.lexicon_groups_select_all()}
        />
        <span class="text-xs text-muted-foreground tabular-nums">
          {m.lexicon_groups_selected_count({ count: checkedIds.length })}
        </span>
        {#if someChecked}
          <DropdownMenu>
            <DropdownMenuTrigger>
              {#snippet child({ props })}
                <Button size="sm" variant="outline" disabled={batching} {...props}>
                  {m.lexicon_batch_actions()}
                  <ChevronDownIcon />
                </Button>
              {/snippet}
            </DropdownMenuTrigger>
            <DropdownMenuContent align="start">
              <DropdownMenuItem onSelect={() => void handleBatchEnable(true)}>
                {m.lexicon_batch_enable()}
              </DropdownMenuItem>
              <DropdownMenuItem onSelect={() => void handleBatchEnable(false)}>
                {m.lexicon_batch_disable()}
              </DropdownMenuItem>
              <DropdownMenuItem variant="destructive" onSelect={openBatchDelete}>
                {m.lexicon_batch_delete()}
              </DropdownMenuItem>
            </DropdownMenuContent>
          </DropdownMenu>
        {/if}
      </div>
      <Button size="sm" variant="outline" onclick={exitAdjust}>
        {m.lexicon_groups_done()}
      </Button>
    {:else}
      <div class="flex shrink-0 items-center gap-2">
        <Button size="sm" variant="outline" onclick={() => void handleImportGroup()}>
          {m.lexicon_import_group()}
        </Button>
        <Button size="sm" onclick={openCreate}>
          {m.lexicon_new_group()}
        </Button>
      </div>
      <Button
        size="sm"
        variant="outline"
        onclick={enterAdjust}
        disabled={checkableGroups.length === 0}
      >
        {m.lexicon_groups_adjust()}
      </Button>
    {/if}
  </div>
  <ScrollArea class="min-h-0 flex-1">
    <div class="flex flex-col gap-1 pr-1">
      {#each lexiconState.value.groups as group, groupIndex (group.id)}
        {const selected = $derived(group.id === selectedId)}
        {const count = $derived(entriesOfGroup(lexiconState.value.entries, group.id).length)}
        <div class="rounded-lg px-1 py-1">
          <div class="flex items-center gap-1">
            {#if adjusting}
              <Checkbox
                checked={checkedIds.includes(group.id)}
                onCheckedChange={() => toggleCheck(group.id)}
                disabled={group.is_global}
                aria-label={groupLabel(group)}
              />
            {/if}
            <Button
              variant={selected ? "secondary" : "ghost"}
              class={cn(
                "min-w-0 flex-1 justify-start gap-2 px-2 font-normal",
                selected && "font-medium",
              )}
              onclick={() => onSelect(group.id)}
              aria-current={selected ? "true" : undefined}
            >
              <span class="min-w-0 flex-1 truncate text-left text-sm">
                {groupLabel(group)}
                <span class="text-muted-foreground tabular-nums"> ({count})</span>
              </span>
              {#if group.is_global}
                <Badge>{m.lexicon_always_on()}</Badge>
              {/if}
            </Button>
            {#if adjusting}
              {#if !group.is_global}
                <div class="flex shrink-0 items-center gap-0.5">
                  <Button
                    variant="ghost"
                    size="icon-xs"
                    disabled={groupIndex <= 1}
                    onclick={() => void moveLexiconGroup(group.id, "up")}
                    aria-label={m.lexicon_move_up()}
                    title={m.lexicon_move_up()}
                  >
                    <ChevronUpIcon />
                  </Button>
                  <Button
                    variant="ghost"
                    size="icon-xs"
                    disabled={groupIndex === lexiconState.value.groups.length - 1}
                    onclick={() => void moveLexiconGroup(group.id, "down")}
                    aria-label={m.lexicon_move_down()}
                    title={m.lexicon_move_down()}
                  >
                    <ChevronDownIcon />
                  </Button>
                </div>
              {/if}
            {:else if !group.is_global}
              <Switch
                checked={isActive(group.id)}
                onCheckedChange={() => void setLexiconGroupEnabled(group.id, !isActive(group.id))}
                aria-label={`${groupLabel(group)} - ${isActive(group.id) ? m.lexicon_disable() : m.lexicon_enable()}`}
              />
              <DropdownMenu>
                <DropdownMenuTrigger>
                  {#snippet child({ props })}
                    <Button
                      variant="ghost"
                      size="icon-sm"
                      {...props}
                      aria-label={m.lexicon_more_actions()}
                      title={m.lexicon_more_actions()}
                    >
                      <EllipsisIcon />
                    </Button>
                  {/snippet}
                </DropdownMenuTrigger>
                <DropdownMenuContent align="end">
                  <DropdownMenuItem onSelect={() => openRename(group)}>
                    {m.lexicon_rename_group()}
                  </DropdownMenuItem>
                  <DropdownMenuItem onSelect={() => void exportLexiconGroup(group.id)}>
                    {m.lexicon_export_group()}
                  </DropdownMenuItem>
                  <DropdownMenuItem
                    variant="destructive"
                    onSelect={() => {
                      deletingGroupIds = [group.id];
                      confirmDeleteGroup = true;
                    }}
                  >
                    {m.lexicon_delete_group()}
                  </DropdownMenuItem>
                </DropdownMenuContent>
              </DropdownMenu>
            {/if}
          </div>
        </div>
      {/each}
    </div>
  </ScrollArea>
</div>

<GroupEditorDialog bind:open={editorOpen} {editing} onCreated={(id) => onSelect(id)} />

<ConfirmDialog
  bind:open={confirmDeleteGroup}
  title={deletingGroupIds.length > 1
    ? m.lexicon_delete_groups_confirm_title({ count: deletingGroupIds.length })
    : m.lexicon_delete_group_confirm_title()}
  description={deletingGroupIds.length > 1
    ? m.lexicon_delete_groups_confirm_description({ count: deletingGroupIds.length })
    : m.lexicon_delete_group_confirm_description()}
  cancelLabel={m.lexicon_cancel()}
  confirmLabel={m.lexicon_delete()}
  variant="destructive"
  onConfirm={() => {
    const ids = deletingGroupIds;
    deletingGroupIds = [];
    if (ids.length === 0) return;
    if (ids.includes(selectedId)) onSelect(null);
    if (ids.length === 1) void deleteLexiconGroup(ids[0]);
    else void batchDeleteLexiconGroups(ids);
  }}
/>
