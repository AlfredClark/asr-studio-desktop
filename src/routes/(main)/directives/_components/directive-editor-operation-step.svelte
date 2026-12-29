<script lang="ts">
  // 指令编辑器第二步：按键序列录制或插入文本；草稿与事件全部由父组件持有。
  import { Badge } from "#components/shadcn-svelte/badge";
  import { Button } from "#components/shadcn-svelte/button";
  import { Textarea } from "#components/shadcn-svelte/textarea";
  import XIcon from "@lucide/svelte/icons/x";
  import type { DirectiveAction } from "#libs/commands/types";
  import { keyLabel } from "#libs/directives/key-registry";
  import { m } from "#libs/i18n/paraglide/messages";
  import type { DirectiveEditorErrors, OperationKind } from "./directive-editor-form";
  import KeyboardRecorder from "./keyboard-recorder.svelte";

  let {
    operation,
    actions,
    insertText,
    recordMode,
    errors,
    unclosed,
    onSelectOperation,
    onRecordModeChange,
    onClearActions,
    onKeyToggle,
    onKeyPress,
    onKeyRelease,
    onRemoveAction,
    onAutoClose,
    onInsertTextInput,
  }: {
    operation: OperationKind;
    actions: DirectiveAction[];
    insertText: string;
    recordMode: "hold" | "toggle";
    errors: DirectiveEditorErrors;
    unclosed: string[];
    onSelectOperation: (kind: OperationKind) => void;
    onRecordModeChange: (mode: "hold" | "toggle") => void;
    onClearActions: () => void;
    onKeyToggle: (key: string) => void;
    onKeyPress: (key: string) => void;
    onKeyRelease: (key: string) => void;
    onRemoveAction: (index: number) => void;
    onAutoClose: () => void;
    onInsertTextInput: (value: string) => void;
  } = $props();
</script>

<div class="flex flex-col gap-3">
  <div class="flex flex-wrap items-center gap-2">
    <div
      class="flex shrink-0 items-center gap-1"
      role="group"
      aria-label={m.directives_operation_type()}
    >
      <Button
        variant={operation === "keys" ? "default" : "outline"}
        size="sm"
        aria-pressed={operation === "keys"}
        onclick={() => onSelectOperation("keys")}
      >
        {m.directives_operation_keys()}
      </Button>
      <Button
        variant={operation === "text" ? "default" : "outline"}
        size="sm"
        aria-pressed={operation === "text"}
        onclick={() => onSelectOperation("text")}
      >
        {m.directives_operation_text()}
      </Button>
    </div>
    {#if operation === "keys"}
      <span class="min-w-0 flex-1 text-sm font-medium">
        {m.directives_actions()} ({actions.length}){#if unclosed.length > 0}<span
            class="font-normal text-muted-foreground"
          >
            · {m.directives_holding()}：{unclosed.map((key) => keyLabel(key)).join(", ")}
          </span>{/if}{#if errors.balance != null}<span class="font-normal text-destructive">
            · {errors.balance}
          </span>{/if}
      </span>
      <div class="flex shrink-0 items-center gap-2">
        {#if unclosed.length > 0}
          <Button variant="outline" size="sm" onclick={onAutoClose}>
            {m.directives_auto_close()}
          </Button>
        {/if}
        <div class="flex items-center gap-1" role="group" aria-label={m.directives_actions()}>
          <Button
            variant={recordMode === "hold" ? "default" : "outline"}
            size="sm"
            onclick={() => onRecordModeChange("hold")}
          >
            {m.directives_record_hold()}
          </Button>
          <Button
            variant={recordMode === "toggle" ? "default" : "outline"}
            size="sm"
            onclick={() => onRecordModeChange("toggle")}
          >
            {m.directives_record_toggle()}
          </Button>
        </div>
        <Button variant="ghost" size="sm" onclick={onClearActions} disabled={actions.length === 0}>
          {m.directives_clear_actions()}
        </Button>
      </div>
    {/if}
  </div>
  {#if operation === "keys"}
    <div class="flex flex-col gap-1.5">
      {#if actions.length === 0}
        <p class="text-sm text-muted-foreground">{m.directives_actions_empty()}</p>
      {:else}
        <div class="flex flex-wrap items-center gap-1.5">
          {#each actions as action, index (index)}
            <span class="inline-flex items-center">
              <Badge variant={action.direction === "press" ? "default" : "secondary"} class="h-7">
                {index + 1}. {keyLabel(action.key)}
                {action.direction === "press" ? "↓" : "↑"}
              </Badge>
              <Button
                variant="ghost"
                size="icon-xs"
                onclick={() => onRemoveAction(index)}
                aria-label={m.directives_remove_action()}
                title={m.directives_remove_action()}
              >
                <XIcon />
              </Button>
            </span>
          {/each}
        </div>
      {/if}
      <div class="w-full overflow-x-auto overflow-y-hidden">
        <KeyboardRecorder
          {actions}
          mode={recordMode}
          onPress={onKeyPress}
          onRelease={onKeyRelease}
          onToggle={onKeyToggle}
        />
      </div>
    </div>
  {:else}
    <div class="flex flex-col gap-1.5">
      <label class="flex flex-col gap-1 text-sm">
        <span class="font-medium">{m.directives_insert_text()}</span>
        <Textarea
          value={insertText}
          oninput={(event) => onInsertTextInput(event.currentTarget.value)}
          rows={10}
          class="min-h-56 font-mono"
          aria-label={m.directives_insert_text()}
          aria-invalid={errors.text != null}
        />
        {#if errors.text != null}
          <span class="text-xs text-destructive">{errors.text}</span>
        {/if}
      </label>
      <p class="text-xs text-muted-foreground">{m.directives_insert_text_hint()}</p>
    </div>
  {/if}
</div>
