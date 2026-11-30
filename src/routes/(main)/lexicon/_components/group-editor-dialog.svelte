<script lang="ts">
  // 分组编辑弹窗：新建与重命名双模式，`editing == null` 即新建。
  // 单个名称字段，空名禁用保存；新建成功经 `onCreated` 回传 id，调用方选中。
  import { Button } from "#components/shadcn-svelte/button";
  import { Input } from "#components/shadcn-svelte/input";
  import {
    Dialog,
    DialogContent,
    DialogDescription,
    DialogFooter,
    DialogHeader,
    DialogTitle,
  } from "#components/shadcn-svelte/dialog";
  import { m } from "#libs/i18n/paraglide/messages";
  import type { LexiconGroup } from "#libs/commands/types";
  import { createLexiconGroup, renameLexiconGroup } from "#libs/hooks/lexicon.svelte";

  /** 弹窗开关（父组件双向绑定）、编辑目标（空即新建）、新建成功回调（回传 id） */
  let {
    open = $bindable(false),
    editing,
    onCreated,
  }: {
    open: boolean;
    editing: LexiconGroup | null;
    onCreated: (id: string) => void;
  } = $props();

  /** 名称草稿：打开时从编辑目标回填 */
  let draftName = $state("");
  /** 保存途中禁用，避免重复提交 */
  let editorBusy = $state(false);

  $effect(() => {
    if (open) {
      draftName = editing?.name ?? "";
      editorBusy = false;
    }
  });

  /** 保存分组：空名直接拦截；新建成功回传 id 后关窗 */
  async function handleSaveGroup(): Promise<void> {
    if (editorBusy || draftName.trim() === "") return;
    editorBusy = true;
    try {
      if (editing == null) {
        const id = await createLexiconGroup(draftName);
        if (id == null) return;
        onCreated(id);
      } else {
        if (!(await renameLexiconGroup(editing.id, draftName))) return;
      }
      open = false;
    } finally {
      editorBusy = false;
    }
  }
</script>

<Dialog bind:open>
  <DialogContent aria-label={editing == null ? m.lexicon_new_group() : m.lexicon_rename_group()}>
    <DialogHeader>
      <DialogTitle>
        {editing == null ? m.lexicon_new_group() : m.lexicon_rename_group()}
      </DialogTitle>
      <DialogDescription>{m.lexicon_group_editor_hint()}</DialogDescription>
    </DialogHeader>
    <label class="flex flex-col gap-1 text-sm">
      <span class="font-medium">{m.lexicon_group_name()}</span>
      <Input
        value={draftName}
        oninput={(event) => (draftName = event.currentTarget.value)}
        onkeydown={(event) => {
          if (event.key === "Enter") void handleSaveGroup();
        }}
      />
    </label>
    <DialogFooter>
      <Button variant="outline" onclick={() => (open = false)}>
        {m.lexicon_cancel()}
      </Button>
      <Button
        onclick={() => void handleSaveGroup()}
        disabled={editorBusy || draftName.trim() === ""}
      >
        {m.lexicon_save()}
      </Button>
    </DialogFooter>
  </DialogContent>
</Dialog>
