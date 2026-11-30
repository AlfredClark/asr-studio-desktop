<script lang="ts">
  // 指令页组装：左列表右详情，选中态放页面局部；数据来自跨页面共享的 directiveState。
  // 正常模式行内只保留启用切换/编辑/删除；调整模式行首复选框 + 上移/下移，支持批量启用/禁用/删除。
  import { onMount } from "svelte";
  import ChevronDownIcon from "@lucide/svelte/icons/chevron-down";
  import { ScrollArea } from "#components/shadcn-svelte/scroll-area";
  import { Button } from "#components/shadcn-svelte/button";
  import { Checkbox } from "#components/shadcn-svelte/checkbox";
  import {
    DropdownMenu,
    DropdownMenuContent,
    DropdownMenuItem,
    DropdownMenuTrigger,
  } from "#components/shadcn-svelte/dropdown-menu";
  import {
    ResizableHandle,
    ResizablePane,
    ResizablePaneGroup,
  } from "#components/shadcn-svelte/resizable";
  import ConfirmDialog from "#components/common/confirm-dialog.svelte";
  import { m } from "#libs/i18n/paraglide/messages";
  import type { Directive } from "#libs/commands/types";
  import {
    deleteDirective,
    deleteDirectives,
    directiveState,
    exportDirectives,
    importDirectives,
    moveDirective,
    refreshDirectives,
    setDirectiveEnabled,
    setDirectivesEnabled,
  } from "#libs/hooks/directives.svelte";
  import DirectiveDetail from "./_components/directive-detail.svelte";
  import DirectiveEditorDialog from "./_components/directive-editor-dialog.svelte";
  import DirectiveListItem from "./_components/directive-list-item.svelte";

  /** 当前选中的指令 id：只放会话内存，不落盘 */
  let selectedId = $state<string | null>(null);

  /** 加载中 / 加载失败；失败给重试入口 */
  let loading = $state(true);
  let loadFailed = $state(false);

  /** 编辑弹窗开关：`editing == null` 即新建 */
  let editorOpen = $state(false);
  let editing = $state<Directive | null>(null);

  /** 删除确认弹窗开关与待删 id 列表：单删为单个元素，批量为勾选快照 */
  let confirmDelete = $state(false);
  let deletingIds = $state<string[]>([]);

  /** 正在移动的指令 id：期间禁用移动按钮，避免并发请求 */
  let movingId = $state<string | null>(null);

  /** 调整模式：行首复选框 + 上移/下移，隐藏单行启用/编辑/删除 */
  let adjusting = $state(false);

  /** 调整模式下的勾选 id：只放会话内存，不落盘 */
  let checkedIds = $state<string[]>([]);

  /** 批量操作进行中：期间禁用批量菜单，避免并发请求 */
  let batching = $state(false);

  /** 当前选中的指令：被删即为空，交回落逻辑处理 */
  const selected = $derived(
    directiveState.value.find((directive) => directive.id === selectedId) ?? null,
  );

  /** 全选态：工具行复选框的三态来源 */
  const allChecked = $derived(
    directiveState.value.length > 0 && checkedIds.length === directiveState.value.length,
  );

  /** 半选态：有勾选但未全选，且批量按钮的显隐依据 */
  const someChecked = $derived(checkedIds.length > 0);

  // 选中兜底：读条目写选中，两者不是同一批状态，不形成回路
  $effect(() => {
    const directives = directiveState.value;
    if (selectedId != null && directives.some((directive) => directive.id === selectedId)) return;
    selectedId = directives[0]?.id ?? null;
  });

  // 勾选兜底：剔除已不存在的 id（删除 / 刷新后），与选中兜底同一思路
  $effect(() => {
    if (checkedIds.every((id) => directiveState.value.some((directive) => directive.id === id)))
      return;
    checkedIds = checkedIds.filter((id) =>
      directiveState.value.some((directive) => directive.id === id),
    );
  });

  /** 打开新建弹窗 */
  function openCreate(): void {
    editing = null;
    editorOpen = true;
  }

  /** 打开编辑弹窗：回填当前值 */
  function openEdit(directive: Directive): void {
    editing = directive;
    editorOpen = true;
  }

  /** 进入调整模式：清空上次勾选 */
  function enterAdjust(): void {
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
    checkedIds = allChecked ? [] : directiveState.value.map((directive) => directive.id);
  }

  /** 单行勾选切换 */
  function toggleCheck(id: string): void {
    checkedIds = checkedIds.includes(id)
      ? checkedIds.filter((checked) => checked !== id)
      : [...checkedIds, id];
  }

  /** 确认删除：单删调单条，批量调批量；命中选中项回落逻辑自动切首项 */
  async function handleConfirmDelete(): Promise<void> {
    const ids = deletingIds;
    deletingIds = [];
    if (ids.length === 0) return;
    if (selectedId != null && ids.includes(selectedId)) selectedId = null;
    if (ids.length === 1) {
      await deleteDirective(ids[0]);
    } else {
      await deleteDirectives(ids);
    }
  }

  /** 批量启用 / 禁用选中：期间禁用菜单，完成后留在调整模式 */
  async function handleBatchEnable(enabled: boolean): Promise<void> {
    if (batching || checkedIds.length === 0) return;
    batching = true;
    try {
      await setDirectivesEnabled(checkedIds, enabled);
    } finally {
      batching = false;
    }
  }

  /** 批量删除：快照勾选后走二次确认 */
  function openBatchDelete(): void {
    if (checkedIds.length === 0) return;
    deletingIds = [...checkedIds];
    confirmDelete = true;
  }

  /** 从 JSON 文件导入指令：成功后选中首条，便于核对 */
  async function handleImport(): Promise<void> {
    const id = await importDirectives();
    if (id != null) selectedId = id;
  }

  /** 上移 / 下移单步：一次只放行一个请求，落盘后由 hook 刷新列表 */
  async function handleMove(id: string, direction: "up" | "down"): Promise<void> {
    if (movingId != null) return;
    movingId = id;
    try {
      await moveDirective(id, direction);
    } finally {
      movingId = null;
    }
  }

  /** 拉取指令表：挂载与重试共用，失败切错误态 */
  async function load(): Promise<void> {
    loading = true;
    loadFailed = false;
    try {
      loadFailed = !(await refreshDirectives());
    } finally {
      loading = false;
    }
  }

  onMount(() => {
    void load();
  });
</script>

<!-- 整页左右分栏并占满页面：左列表右详情，各自独立滚动 -->
<div class="h-full w-full" data-testid="directives-page">
  {#if loading}
    <div class="flex h-full items-center justify-center">
      <p class="text-sm text-muted-foreground">{m.directives_loading()}</p>
    </div>
  {:else if loadFailed}
    <div class="flex h-full flex-col items-center justify-center gap-2">
      <p class="text-sm text-muted-foreground">{m.directives_load_failed()}</p>
      <Button size="sm" onclick={() => void load()}>{m.directives_retry()}</Button>
    </div>
  {:else}
    <ResizablePaneGroup direction="horizontal" class="h-full gap-2">
      <ResizablePane defaultSize={30} minSize={22}>
        <div class="flex h-full flex-col gap-2 p-4">
          <div class="flex shrink-0 items-baseline justify-between gap-2">
            <h2 class="text-sm font-medium">{m.directives_list_title()}</h2>
            <span class="text-xs text-muted-foreground tabular-nums">
              {m.directives_list_count({ count: directiveState.value.length })}
            </span>
          </div>
          <p class="shrink-0 text-xs text-muted-foreground">{m.directives_description()}</p>
          <div class="flex shrink-0 items-center justify-between gap-2">
            {#if adjusting}
              <div class="flex min-w-0 items-center gap-2">
                <Checkbox
                  checked={allChecked}
                  indeterminate={someChecked && !allChecked}
                  onCheckedChange={toggleAll}
                  disabled={directiveState.value.length === 0}
                  aria-label={m.directives_select_all()}
                />
                <span class="text-xs text-muted-foreground tabular-nums">
                  {m.directives_selected_count({ count: checkedIds.length })}
                </span>
                {#if someChecked}
                  <DropdownMenu>
                    <DropdownMenuTrigger>
                      {#snippet child({ props })}
                        <Button size="sm" variant="outline" disabled={batching} {...props}>
                          {m.directives_batch_actions()}
                          <ChevronDownIcon />
                        </Button>
                      {/snippet}
                    </DropdownMenuTrigger>
                    <DropdownMenuContent align="start">
                      <DropdownMenuItem onSelect={() => void handleBatchEnable(true)}>
                        {m.directives_batch_enable()}
                      </DropdownMenuItem>
                      <DropdownMenuItem onSelect={() => void handleBatchEnable(false)}>
                        {m.directives_batch_disable()}
                      </DropdownMenuItem>
                      <DropdownMenuItem onSelect={() => void exportDirectives(checkedIds)}>
                        {m.directives_export_selected()}
                      </DropdownMenuItem>
                      <DropdownMenuItem variant="destructive" onSelect={openBatchDelete}>
                        {m.directives_batch_delete()}
                      </DropdownMenuItem>
                    </DropdownMenuContent>
                  </DropdownMenu>
                {/if}
              </div>
              <Button size="sm" variant="outline" onclick={exitAdjust}>
                {m.directives_done()}
              </Button>
            {:else}
              <div class="flex shrink-0 items-center gap-2">
                <Button size="sm" variant="outline" onclick={() => void handleImport()}>
                  {m.directives_import()}
                </Button>
                <Button size="sm" onclick={openCreate}>{m.directives_new()}</Button>
              </div>
              <Button
                size="sm"
                variant="outline"
                onclick={enterAdjust}
                disabled={directiveState.value.length === 0}
              >
                {m.directives_adjust()}
              </Button>
            {/if}
          </div>
          {#if directiveState.value.length === 0}
            <div class="flex min-h-0 flex-1 items-center justify-center">
              <p class="text-sm text-muted-foreground">{m.directives_empty()}</p>
            </div>
          {:else}
            <ScrollArea class="min-h-0 flex-1">
              <div class="flex flex-col gap-1 pr-1">
                {#each directiveState.value as directive, directiveIndex (directive.id)}
                  <div class="relative" role="listitem">
                    <DirectiveListItem
                      {directive}
                      {adjusting}
                      checked={checkedIds.includes(directive.id)}
                      onCheckedChange={() => toggleCheck(directive.id)}
                      selected={directive.id === selected?.id}
                      onSelect={() => (selectedId = directive.id)}
                      onToggle={() => void setDirectiveEnabled(directive.id, !directive.enabled)}
                      onEdit={() => openEdit(directive)}
                      canMoveUp={directiveIndex > 0}
                      canMoveDown={directiveIndex < directiveState.value.length - 1}
                      moving={movingId != null}
                      onMove={(direction) => void handleMove(directive.id, direction)}
                      onDelete={() => {
                        deletingIds = [directive.id];
                        confirmDelete = true;
                      }}
                    />
                  </div>
                {/each}
              </div>
            </ScrollArea>
          {/if}
        </div>
      </ResizablePane>
      <ResizableHandle withHandle />
      <ResizablePane defaultSize={70} minSize={45}>
        <div class="flex h-full flex-col gap-2 p-4">
          <DirectiveDetail
            directive={selected}
            editable={!adjusting}
            onEdit={() => selected && openEdit(selected)}
          />
        </div>
      </ResizablePane>
    </ResizablePaneGroup>
  {/if}
</div>

<DirectiveEditorDialog bind:open={editorOpen} {editing} />

<ConfirmDialog
  bind:open={confirmDelete}
  title={deletingIds.length > 1
    ? m.directives_delete_selected_title({ count: deletingIds.length })
    : m.directives_delete_confirm_title()}
  description={deletingIds.length > 1
    ? m.directives_delete_selected_description({ count: deletingIds.length })
    : m.directives_delete_confirm_description()}
  cancelLabel={m.directives_cancel()}
  confirmLabel={m.directives_delete()}
  variant="destructive"
  onConfirm={() => {
    confirmDelete = false;
    void handleConfirmDelete();
  }}
/>
