<script lang="ts">
  // 指令编辑器第一步：名称、触发文本、拼音、间隔与容错；只经 props + 回调读写父草稿。
  import { Button } from "#components/shadcn-svelte/button";
  import { Input } from "#components/shadcn-svelte/input";
  import { Switch } from "#components/shadcn-svelte/switch";
  import {
    DIRECTIVE_INTERVAL_MAX,
    DIRECTIVE_INTERVAL_MIN,
    DIRECTIVE_TOLERANCE_MAX,
  } from "#libs/hooks/directives.svelte";
  import { m } from "#libs/i18n/paraglide/messages";
  import type { DirectiveEditorErrors, OperationKind } from "./directive-editor-form";

  let {
    name,
    triggerText,
    pinyin,
    enabled,
    interval,
    fuzzy,
    tolerance,
    operation,
    saving,
    errors,
    onNameInput,
    onTriggerInput,
    onPinyinInput,
    onRegeneratePinyin,
    onIntervalInput,
    onEnabledChange,
    onToleranceInput,
    onFuzzyChange,
  }: {
    name: string;
    triggerText: string;
    pinyin: string;
    enabled: boolean;
    interval: string;
    fuzzy: boolean;
    tolerance: string;
    operation: OperationKind;
    saving: boolean;
    errors: DirectiveEditorErrors;
    onNameInput: (value: string) => void;
    onTriggerInput: (value: string) => void;
    onPinyinInput: (value: string) => void;
    onRegeneratePinyin: () => void;
    onIntervalInput: (value: string) => void;
    onEnabledChange: (checked: boolean) => void;
    onToleranceInput: (value: string) => void;
    onFuzzyChange: (checked: boolean) => void;
  } = $props();
</script>

<div class="flex flex-col gap-3">
  <div class="grid grid-cols-1 gap-3 sm:grid-cols-2">
    <label class="flex flex-col gap-1 text-sm">
      <span class="font-medium">{m.directives_name()}</span>
      <Input
        value={name}
        oninput={(event) => onNameInput(event.currentTarget.value)}
        aria-invalid={errors.name != null}
      />
      {#if errors.name != null}
        <span class="text-xs text-destructive">{errors.name}</span>
      {/if}
    </label>
    <div class="flex flex-col gap-1 text-sm">
      <span class="font-medium">{m.directives_trigger_text()}</span>
      <Input
        value={triggerText}
        oninput={(event) => onTriggerInput(event.currentTarget.value)}
        aria-label={m.directives_trigger_text()}
        aria-invalid={errors.trigger != null}
      />
      {#if errors.trigger != null}
        <span class="text-xs text-destructive">{errors.trigger}</span>
      {/if}
    </div>
    <div class="flex flex-col gap-1 text-sm sm:col-span-2">
      <span class="font-medium">{m.directives_trigger_pinyin()}</span>
      <div class="flex items-center gap-2">
        <Input
          value={pinyin}
          oninput={(event) => onPinyinInput(event.currentTarget.value)}
          class="min-w-0 flex-1"
          aria-label={m.directives_trigger_pinyin()}
        />
        <Button
          variant="outline"
          size="sm"
          onclick={onRegeneratePinyin}
          disabled={saving || triggerText.trim() === ""}
        >
          {m.directives_regenerate_pinyin()}
        </Button>
      </div>
      <p class="text-xs text-muted-foreground">{m.pinyin_suggestion_hint()}</p>
    </div>
    <div class="flex flex-col gap-1 text-sm">
      <span class="font-medium">{m.directives_interval()}</span>
      <div class="flex items-center gap-2">
        <Input
          type="number"
          min={DIRECTIVE_INTERVAL_MIN}
          max={DIRECTIVE_INTERVAL_MAX}
          value={interval}
          oninput={(event) => onIntervalInput(event.currentTarget.value)}
          class="min-w-0 flex-1"
          aria-label={m.directives_interval()}
          disabled={operation === "text"}
        />
        <label class="flex shrink-0 items-center gap-2 text-sm">
          <span class="font-medium">{m.directives_enabled_label()}</span>
          <Switch checked={enabled} onCheckedChange={onEnabledChange} />
        </label>
      </div>
      <p class="text-xs text-muted-foreground">{m.directives_interval_hint()}</p>
    </div>
    <div class="flex flex-col gap-1 text-sm">
      <span class="font-medium">{m.directives_tolerance()}</span>
      <div class="flex items-center gap-2">
        <Input
          type="number"
          min={1}
          max={DIRECTIVE_TOLERANCE_MAX}
          value={tolerance}
          oninput={(event) => onToleranceInput(event.currentTarget.value)}
          class="min-w-0 flex-1"
          aria-label={m.directives_tolerance()}
          disabled={!fuzzy}
        />
        <label class="flex shrink-0 items-center gap-2 text-sm">
          <span class="font-medium">{m.directives_enabled_label()}</span>
          <Switch checked={fuzzy} onCheckedChange={onFuzzyChange} />
        </label>
      </div>
      <p class="text-xs text-muted-foreground">{m.directives_tolerance_hint()}</p>
    </div>
  </div>
</div>
