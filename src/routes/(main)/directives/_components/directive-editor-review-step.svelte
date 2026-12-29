<script lang="ts">
  // 指令编辑器第三步：确认摘要与演示；只读展示父组件传入的草稿。
  import { Badge } from "#components/shadcn-svelte/badge";
  import type { DirectiveAction } from "#libs/commands/types";
  import { keyLabel } from "#libs/directives/key-registry";
  import { m } from "#libs/i18n/paraglide/messages";
  import type { OperationKind } from "./directive-editor-form";
  import DirectiveDemo from "./directive-demo.svelte";

  let {
    name,
    triggerText,
    pinyin,
    operation,
    intervalMs,
    actions,
    insertText,
  }: {
    name: string;
    triggerText: string;
    pinyin: string;
    operation: OperationKind;
    intervalMs: number;
    actions: DirectiveAction[];
    insertText: string;
  } = $props();
</script>

<div class="flex flex-col gap-3">
  <dl class="grid shrink-0 grid-cols-2 gap-2 text-sm">
    <div class="flex min-w-0 gap-2">
      <dt class="shrink-0 font-medium">{m.directives_directive_name()}</dt>
      <dd class="min-w-0 flex-1 truncate">{name.trim()}</dd>
    </div>
    <div class="flex min-w-0 gap-2">
      <dt class="shrink-0 font-medium">{m.directives_trigger_text()}</dt>
      <dd class="min-w-0 flex-1 truncate">{triggerText.trim()}</dd>
    </div>
    <div class="flex min-w-0 gap-2">
      <dt class="shrink-0 font-medium">{m.directives_trigger_pinyin_label()}</dt>
      <dd class="min-w-0 flex-1 truncate text-muted-foreground">{pinyin}</dd>
    </div>
    <div class="flex min-w-0 gap-2">
      <dt class="shrink-0 font-medium">{m.directives_operation_type()}</dt>
      <dd class="min-w-0 flex-1 truncate">
        {operation === "text" ? m.directives_operation_text() : m.directives_operation_keys()}
      </dd>
    </div>
    {#if operation === "keys"}
      <div class="flex min-w-0 gap-2">
        <dt class="shrink-0 font-medium">{m.directives_interval_label()}</dt>
        <dd class="shrink-0 tabular-nums">{intervalMs} ms</dd>
      </div>
    {/if}
  </dl>
  {#if operation === "text"}
    <div class="flex flex-col gap-1.5">
      <p class="text-sm font-medium">{m.directives_text_preview()}</p>
      <pre
        class="max-h-64 overflow-auto rounded-md border bg-muted/40 p-3 font-mono text-sm break-words whitespace-pre-wrap">{insertText}</pre>
    </div>
  {:else}
    <div class="flex flex-col gap-1.5">
      <p class="text-sm font-medium">{m.directives_actions()} ({actions.length})</p>
      <div class="flex flex-wrap gap-1.5">
        {#each actions as action, index (index)}
          <Badge variant={action.direction === "press" ? "default" : "secondary"} class="h-7">
            {index + 1}. {keyLabel(action.key)}
            {action.direction === "press" ? "↓" : "↑"}
          </Badge>
        {/each}
      </div>
    </div>
    <div class="flex flex-col gap-1.5">
      <p class="text-sm font-medium">{m.directives_demo_title()}</p>
      <DirectiveDemo {actions} {intervalMs} />
    </div>
  {/if}
</div>
