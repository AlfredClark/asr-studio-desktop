<script lang="ts">
  // 指令编辑弹窗：新建与编辑双模式，`editing == null` 即新建；
  // 新建分三步走完，编辑单页展开直接保存（保存前复核逻辑共用）。
  // 触发词 → 操作（按键序列或插入文本）→ 确认：拼音自动建议照抄词条编辑器；
  // 校验全部内联，保存前复核并跳回出错步骤。
  import { Badge } from "#components/shadcn-svelte/badge";
  import { Button } from "#components/shadcn-svelte/button";
  import { Input } from "#components/shadcn-svelte/input";
  import { ScrollArea } from "#components/shadcn-svelte/scroll-area";
  import { Switch } from "#components/shadcn-svelte/switch";
  import { Textarea } from "#components/shadcn-svelte/textarea";
  import XIcon from "@lucide/svelte/icons/x";
  import {
    Dialog,
    DialogContent,
    DialogDescription,
    DialogFooter,
    DialogHeader,
    DialogTitle,
  } from "#components/shadcn-svelte/dialog";
  import type { Directive } from "#libs/commands/types";
  import { isKeyHeld, keyLabel, unclosedKeys } from "#libs/directives/key-registry";
  import {
    DIRECTIVE_INTERVAL_MAX,
    DIRECTIVE_INTERVAL_MIN,
    DIRECTIVE_TOLERANCE_MAX,
    areActionsBalanced,
    createDirective,
    directiveState,
    isTriggerDuplicate,
    normalizeDirectiveText,
    suggestDirectivePinyin,
    updateDirective,
  } from "#libs/hooks/directives.svelte";
  import { m } from "#libs/i18n/paraglide/messages";
  import type { DirectiveAction } from "#libs/commands/types";
  import KeyboardRecorder from "./keyboard-recorder.svelte";
  import DirectiveDemo from "./directive-demo.svelte";

  /** 弹窗开关（父组件双向绑定）与编辑目标（空即新建） */
  let { open = $bindable(false), editing }: { open: boolean; editing: Directive | null } = $props();

  /** 操作类型：按键序列或插入文本；切换时保留两边草稿 */
  type OperationKind = "keys" | "text";

  /** 当前步骤：新建模式 1 触发词 → 2 操作 → 3 确认；编辑模式单页展开，停用 */
  let step = $state(1);
  /** 编辑模式：三块内容单页展开直接保存，不走分步 */
  const isEditing = $derived(editing != null);
  /** 录制模式：按住录制默认，点按切换兼容旧行为 */
  let recordMode = $state<"hold" | "toggle">("hold");

  /** 表单草稿：打开时从编辑目标回填（编辑视为已手改拼音，不再自动覆盖） */
  let draftName = $state("");
  let draftTrigger = $state("");
  let draftPinyin = $state("");
  let pinyinTouched = $state(false);
  let draftEnabled = $state(true);
  let draftInterval = $state("50");
  /** 拼音容错开关：默认关闭（落盘 0），打开后按步进值落盘 */
  let draftFuzzy = $state(false);
  /** 拼音容错步进值：仅开关开时有效，非法回落 1 */
  let draftTolerance = $state("1");
  let draftOperation = $state<OperationKind>("keys");
  let draftActions = $state<DirectiveAction[]>([]);
  let draftInsertText = $state("");
  let saving = $state(false);

  /** 内联校验错误：下一步/保存时设置，编辑对应字段即清除 */
  let errors = $state<{ name?: string; trigger?: string; balance?: string; text?: string }>({});

  $effect(() => {
    if (open) {
      draftName = editing?.name ?? "";
      draftTrigger = editing?.trigger_text ?? "";
      draftPinyin = editing?.trigger_pinyin ?? "";
      // 打开即未手改：新建直接联动；编辑在触发文本改动后才联动（见下述 effect）
      pinyinTouched = false;
      draftEnabled = editing?.enabled ?? true;
      draftInterval = String(editing?.interval_ms ?? 50);
      const savedTolerance = editing?.tolerance ?? 0;
      draftFuzzy = savedTolerance > 0;
      draftTolerance = String(savedTolerance > 0 ? savedTolerance : 1);
      draftOperation = editing?.insert_text != null ? "text" : "keys";
      draftActions = editing != null ? [...editing.actions] : [];
      draftInsertText = editing?.insert_text ?? "";
      saving = false;
      step = 1;
      recordMode = "hold";
      errors = {};
    }
  });

  // 输入触发文本即自动生成拼音：单向联动，改拼音不反向影响触发文本；
  // 新建直接联动，编辑仅在触发文本偏离打开时回填值后联动（打开瞬间不覆盖存量拼音）；
  // 防抖等停顿，未手改、弹窗仍开、文本未变才回填
  $effect(() => {
    const text = draftTrigger.trim();
    if (!open || saving || text === "" || pinyinTouched) {
      return;
    }
    if (editing != null && text === (editing.trigger_text ?? "").trim()) {
      return;
    }
    const timer = setTimeout(() => {
      void (async () => {
        const suggested = await suggestDirectivePinyin(text);
        if (suggested !== "" && open && !pinyinTouched && draftTrigger.trim() === text) {
          draftPinyin = suggested;
        }
      })();
    }, 350);
    return () => clearTimeout(timer);
  });

  /** 按当前触发文本重新生成拼音建议：显式接管拼音，后续触发文本改动不再自动覆盖 */
  async function handleRegeneratePinyin(): Promise<void> {
    if (saving || draftTrigger.trim() === "") return;
    saving = true;
    try {
      const suggested = await suggestDirectivePinyin(draftTrigger);
      if (suggested !== "") {
        draftPinyin = suggested;
        pinyinTouched = true;
      }
    } finally {
      saving = false;
    }
  }

  /** 解析落盘用拼音：为空且触发文本非空时先自动建议 */
  async function resolvePinyin(): Promise<string> {
    let pinyin = draftPinyin;
    if (pinyin.trim() === "" && draftTrigger.trim() !== "") {
      pinyin = await suggestDirectivePinyin(draftTrigger);
    }
    return pinyin;
  }

  /** 解析落盘用间隔：非法钳到后端同口径 */
  function parseIntervalMs(): number {
    const parsed = Number.parseInt(draftInterval, 10);
    if (Number.isNaN(parsed)) return DIRECTIVE_INTERVAL_MIN;
    return Math.min(DIRECTIVE_INTERVAL_MAX, Math.max(DIRECTIVE_INTERVAL_MIN, parsed));
  }

  /** 解析落盘用容错：开关关即 0，非法钳到 1..上限 */
  function parseTolerance(): number {
    if (!draftFuzzy) return 0;
    const parsed = Number.parseInt(draftTolerance, 10);
    if (Number.isNaN(parsed)) return 1;
    return Math.min(DIRECTIVE_TOLERANCE_MAX, Math.max(1, parsed));
  }

  /** 点击键帽（点按模式）：按下↔松开交替，跨键可同时多按 */
  function handleKeyToggle(key: string): void {
    const direction = isKeyHeld(draftActions, key) ? "release" : "press";
    draftActions = [...draftActions, { key, direction }];
  }

  /** 按下键帽（按住模式）：追加按下事件 */
  function handleKeyPress(key: string): void {
    draftActions = [...draftActions, { key, direction: "press" }];
  }

  /** 松开键帽（按住模式）：无对应按下则忽略，避免产生孤立松开 */
  function handleKeyRelease(key: string): void {
    if (!isKeyHeld(draftActions, key)) return;
    draftActions = [...draftActions, { key, direction: "release" }];
  }

  /** 移除单个事件：成对中的一个被删后由平衡校验拦截，保存时跳回按键步 */
  function removeAction(index: number): void {
    draftActions = draftActions.filter((_, i) => i !== index);
  }

  /** 未闭合的按键（按按下顺序）：有残留才展示按住条与自动闭合按钮 */
  const unclosed = $derived(unclosedKeys(draftActions));

  /** 自动闭合：把未松开的键按按下顺序依次松开 */
  function handleAutoClose(): void {
    draftActions = [
      ...draftActions,
      ...unclosed.map((key): DirectiveAction => ({ key, direction: "release" })),
    ];
  }

  // 序列快照：变化即清除平衡错误。提醒只针对点下一步那一刻的快照，
  // 快照比对保证报错写入本身不会触发清除。
  let actionsSnapshot = $state("");
  $effect(() => {
    const snapshot = draftActions.map((action) => `${action.key}:${action.direction}`).join("|");
    if (snapshot !== actionsSnapshot) {
      actionsSnapshot = snapshot;
      if (errors.balance != null) errors = { ...errors, balance: undefined };
    }
  });

  /** 第一步校验：非空 + 判重（去标点文本/拼音），失败留内联错误 */
  async function validateTrigger(): Promise<boolean> {
    const next: typeof errors = {};
    if (draftName.trim() === "") next.name = m.directives_name_empty();
    // 纯标点触发词去标点后为空，运行时永不命中，与空输入同等拦截
    if (draftTrigger.trim() === "" || normalizeDirectiveText(draftTrigger) === "")
      next.trigger = m.directives_trigger_empty();
    if (next.name == null && next.trigger == null) {
      const pinyin = await resolvePinyin();
      if (isTriggerDuplicate(directiveState.value, draftTrigger.trim(), editing?.id, pinyin)) {
        next.trigger = m.directives_trigger_exists();
      }
    }
    errors = { ...errors, name: next.name, trigger: next.trigger };
    return next.name == null && next.trigger == null;
  }

  /** 切换操作类型：不丢弃另一种类型的草稿，仅清除当前操作错误 */
  function handleSelectOperation(kind: OperationKind): void {
    if (draftOperation === kind) return;
    draftOperation = kind;
    errors = { ...errors, balance: undefined, text: undefined };
  }

  /** 第二步校验：按键序列按非空 + 平衡；插入文本按去空白后非空 */
  function validateOperation(): boolean {
    if (draftOperation === "text") {
      const text = draftInsertText.trim() === "" ? m.directives_insert_text_required() : undefined;
      errors = { ...errors, text };
      return text == null;
    }
    let balance: string | undefined;
    if (draftActions.length === 0) {
      balance = m.directives_actions_required();
    } else if (!areActionsBalanced(draftActions)) {
      balance = m.directives_balance_unclosed({ count: unclosed.length });
    }
    errors = { ...errors, balance };
    return balance == null;
  }

  /** 下一步：按步校验，失败停留并展示内联错误 */
  async function handleNext(): Promise<void> {
    if (saving) return;
    if (step === 1) {
      saving = true;
      try {
        if (await validateTrigger()) {
          errors = {};
          step = 2;
        }
      } finally {
        saving = false;
      }
      return;
    }
    if (step === 2 && validateOperation()) {
      errors = { ...errors, balance: undefined, text: undefined };
      step = 3;
    }
  }

  /** 保存：复核全部校验，失败跳回出错步骤；成功关弹窗 */
  async function handleSave(): Promise<void> {
    if (saving) return;
    saving = true;
    try {
      if (!(await validateTrigger())) {
        step = 1;
        return;
      }
      if (!validateOperation()) {
        step = 2;
        return;
      }
      const pinyin = await resolvePinyin();
      const actions = draftOperation === "keys" ? draftActions : [];
      const ok =
        editing == null
          ? await createDirective({
              name: draftName.trim(),
              triggerText: draftTrigger.trim(),
              triggerPinyin: pinyin === "" ? undefined : pinyin,
              enabled: draftEnabled,
              intervalMs: parseIntervalMs(),
              tolerance: parseTolerance(),
              actions,
              insertText: draftOperation === "text" ? draftInsertText : undefined,
            })
          : await updateDirective(editing.id, {
              name: draftName.trim(),
              triggerText: draftTrigger.trim(),
              triggerPinyin: pinyin === "" ? undefined : pinyin,
              enabled: draftEnabled,
              intervalMs: parseIntervalMs(),
              tolerance: parseTolerance(),
              actions,
              // 编辑保存总是携带操作载荷：空串清除文本，回到按键模式
              insertText: draftOperation === "text" ? draftInsertText : "",
            });
      if (ok) open = false;
    } finally {
      saving = false;
    }
  }

  /** 步骤指示：当前步高亮，其余置灰 */
  const stepLabel = $derived(
    step === 1
      ? m.directives_step_trigger()
      : step === 2
        ? m.directives_step_operation()
        : m.directives_step_review(),
  );
</script>

<Dialog bind:open>
  <DialogContent
    aria-label={editing == null ? m.directives_new_title() : m.directives_edit_title()}
    class={isEditing || step !== 1
      ? "flex max-h-[90vh] min-h-0 flex-col sm:max-w-5xl"
      : "flex max-h-[90vh] min-h-0 flex-col sm:max-w-2xl"}
  >
    <DialogHeader class="shrink-0">
      <DialogTitle>
        {editing == null ? m.directives_new_title() : m.directives_edit_title()}
      </DialogTitle>
      <DialogDescription>{m.directives_editor_hint()}</DialogDescription>
    </DialogHeader>
    {#if !isEditing}
      <ol class="flex shrink-0 items-center gap-2 text-xs" aria-label={stepLabel}>
        <li
          aria-current={step === 1 ? "step" : undefined}
          class={step === 1 ? "font-medium text-foreground" : "text-muted-foreground"}
        >
          1. {m.directives_step_trigger()}
        </li>
        <li aria-hidden="true" class="text-muted-foreground">·</li>
        <li
          aria-current={step === 2 ? "step" : undefined}
          class={step === 2 ? "font-medium text-foreground" : "text-muted-foreground"}
        >
          2. {m.directives_step_operation()}
        </li>
        <li aria-hidden="true" class="text-muted-foreground">·</li>
        <li
          aria-current={step === 3 ? "step" : undefined}
          class={step === 3 ? "font-medium text-foreground" : "text-muted-foreground"}
        >
          3. {m.directives_step_review()}
        </li>
      </ol>
    {/if}
    <ScrollArea class="min-h-0 flex-1 overflow-hidden">
      <div class={isEditing ? "flex flex-col gap-6 pr-1" : "pr-1"}>
        {#if isEditing || step === 1}
          <div class="flex flex-col gap-3">
            <div class="grid grid-cols-1 gap-3 sm:grid-cols-2">
              <label class="flex flex-col gap-1 text-sm">
                <span class="font-medium">{m.directives_name()}</span>
                <Input
                  value={draftName}
                  oninput={(event) => {
                    draftName = event.currentTarget.value;
                    errors = { ...errors, name: undefined };
                  }}
                  aria-invalid={errors.name != null}
                />
                {#if errors.name != null}
                  <span class="text-xs text-destructive">{errors.name}</span>
                {/if}
              </label>
              <div class="flex flex-col gap-1 text-sm">
                <span class="font-medium">{m.directives_trigger_text()}</span>
                <Input
                  value={draftTrigger}
                  oninput={(event) => {
                    draftTrigger = event.currentTarget.value;
                    errors = { ...errors, trigger: undefined };
                  }}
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
                    value={draftPinyin}
                    oninput={(event) => {
                      pinyinTouched = true;
                      draftPinyin = event.currentTarget.value;
                    }}
                    class="min-w-0 flex-1"
                    aria-label={m.directives_trigger_pinyin()}
                  />
                  <Button
                    variant="outline"
                    size="sm"
                    onclick={() => void handleRegeneratePinyin()}
                    disabled={saving || draftTrigger.trim() === ""}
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
                    value={draftInterval}
                    oninput={(event) => (draftInterval = event.currentTarget.value)}
                    class="min-w-0 flex-1"
                    aria-label={m.directives_interval()}
                    disabled={draftOperation === "text"}
                  />
                  <label class="flex shrink-0 items-center gap-2 text-sm">
                    <span class="font-medium">{m.directives_enabled_label()}</span>
                    <Switch
                      checked={draftEnabled}
                      onCheckedChange={(checked) => (draftEnabled = checked)}
                    />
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
                    value={draftTolerance}
                    oninput={(event) => (draftTolerance = event.currentTarget.value)}
                    class="min-w-0 flex-1"
                    aria-label={m.directives_tolerance()}
                    disabled={!draftFuzzy}
                  />
                  <label class="flex shrink-0 items-center gap-2 text-sm">
                    <span class="font-medium">{m.directives_enabled_label()}</span>
                    <Switch
                      checked={draftFuzzy}
                      onCheckedChange={(checked) => (draftFuzzy = checked)}
                    />
                  </label>
                </div>
                <p class="text-xs text-muted-foreground">{m.directives_tolerance_hint()}</p>
              </div>
            </div>
          </div>
        {/if}
        {#if isEditing || step === 2}
          <div class="flex flex-col gap-3">
            <div class="flex flex-wrap items-center gap-2">
              <div
                class="flex shrink-0 items-center gap-1"
                role="group"
                aria-label={m.directives_operation_type()}
              >
                <Button
                  variant={draftOperation === "keys" ? "default" : "outline"}
                  size="sm"
                  aria-pressed={draftOperation === "keys"}
                  onclick={() => handleSelectOperation("keys")}
                >
                  {m.directives_operation_keys()}
                </Button>
                <Button
                  variant={draftOperation === "text" ? "default" : "outline"}
                  size="sm"
                  aria-pressed={draftOperation === "text"}
                  onclick={() => handleSelectOperation("text")}
                >
                  {m.directives_operation_text()}
                </Button>
              </div>
              {#if draftOperation === "keys"}
                <span class="min-w-0 flex-1 text-sm font-medium">
                  {m.directives_actions()} ({draftActions.length}){#if unclosed.length > 0}<span
                      class="font-normal text-muted-foreground"
                    >
                      · {m.directives_holding()}：{unclosed.map((key) => keyLabel(key)).join(", ")}
                    </span>{/if}{#if errors.balance != null}<span
                      class="font-normal text-destructive"
                    >
                      · {errors.balance}
                    </span>{/if}
                </span>
                <div class="flex shrink-0 items-center gap-2">
                  {#if unclosed.length > 0}
                    <Button variant="outline" size="sm" onclick={handleAutoClose}>
                      {m.directives_auto_close()}
                    </Button>
                  {/if}
                  <div
                    class="flex items-center gap-1"
                    role="group"
                    aria-label={m.directives_actions()}
                  >
                    <Button
                      variant={recordMode === "hold" ? "default" : "outline"}
                      size="sm"
                      onclick={() => (recordMode = "hold")}
                    >
                      {m.directives_record_hold()}
                    </Button>
                    <Button
                      variant={recordMode === "toggle" ? "default" : "outline"}
                      size="sm"
                      onclick={() => (recordMode = "toggle")}
                    >
                      {m.directives_record_toggle()}
                    </Button>
                  </div>
                  <Button
                    variant="ghost"
                    size="sm"
                    onclick={() => (draftActions = [])}
                    disabled={draftActions.length === 0}
                  >
                    {m.directives_clear_actions()}
                  </Button>
                </div>
              {/if}
            </div>
            {#if draftOperation === "keys"}
              <div class="flex flex-col gap-1.5">
                {#if draftActions.length === 0}
                  <p class="text-sm text-muted-foreground">{m.directives_actions_empty()}</p>
                {:else}
                  <div class="flex flex-wrap items-center gap-1.5">
                    {#each draftActions as action, index (index)}
                      <span class="inline-flex items-center">
                        <Badge
                          variant={action.direction === "press" ? "default" : "secondary"}
                          class="h-7"
                        >
                          {index + 1}. {keyLabel(action.key)}
                          {action.direction === "press" ? "↓" : "↑"}
                        </Badge>
                        <Button
                          variant="ghost"
                          size="icon-xs"
                          onclick={() => removeAction(index)}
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
                    actions={draftActions}
                    mode={recordMode}
                    onPress={handleKeyPress}
                    onRelease={handleKeyRelease}
                    onToggle={handleKeyToggle}
                  />
                </div>
              </div>
            {:else}
              <div class="flex flex-col gap-1.5">
                <label class="flex flex-col gap-1 text-sm">
                  <span class="font-medium">{m.directives_insert_text()}</span>
                  <Textarea
                    value={draftInsertText}
                    oninput={(event) => {
                      draftInsertText = event.currentTarget.value;
                      errors = { ...errors, text: undefined };
                    }}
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
        {/if}
        {#if !isEditing && step === 3}
          <div class="flex flex-col gap-3">
            <dl class="grid shrink-0 grid-cols-2 gap-2 text-sm">
              <div class="flex min-w-0 gap-2">
                <dt class="shrink-0 font-medium">{m.directives_directive_name()}</dt>
                <dd class="min-w-0 flex-1 truncate">{draftName.trim()}</dd>
              </div>
              <div class="flex min-w-0 gap-2">
                <dt class="shrink-0 font-medium">{m.directives_trigger_text()}</dt>
                <dd class="min-w-0 flex-1 truncate">{draftTrigger.trim()}</dd>
              </div>
              <div class="flex min-w-0 gap-2">
                <dt class="shrink-0 font-medium">{m.directives_trigger_pinyin_label()}</dt>
                <dd class="min-w-0 flex-1 truncate text-muted-foreground">{draftPinyin}</dd>
              </div>
              <div class="flex min-w-0 gap-2">
                <dt class="shrink-0 font-medium">{m.directives_operation_type()}</dt>
                <dd class="min-w-0 flex-1 truncate">
                  {draftOperation === "text"
                    ? m.directives_operation_text()
                    : m.directives_operation_keys()}
                </dd>
              </div>
              {#if draftOperation === "keys"}
                <div class="flex min-w-0 gap-2">
                  <dt class="shrink-0 font-medium">{m.directives_interval_label()}</dt>
                  <dd class="shrink-0 tabular-nums">{parseIntervalMs()} ms</dd>
                </div>
              {/if}
            </dl>
            {#if draftOperation === "text"}
              <div class="flex flex-col gap-1.5">
                <p class="text-sm font-medium">{m.directives_text_preview()}</p>
                <pre
                  class="max-h-64 overflow-auto rounded-md border bg-muted/40 p-3 font-mono text-sm break-words whitespace-pre-wrap">{draftInsertText}</pre>
              </div>
            {:else}
              <div class="flex flex-col gap-1.5">
                <p class="text-sm font-medium">
                  {m.directives_actions()} ({draftActions.length})
                </p>
                <div class="flex flex-wrap gap-1.5">
                  {#each draftActions as action, index (index)}
                    <Badge
                      variant={action.direction === "press" ? "default" : "secondary"}
                      class="h-7"
                    >
                      {index + 1}. {keyLabel(action.key)}
                      {action.direction === "press" ? "↓" : "↑"}
                    </Badge>
                  {/each}
                </div>
              </div>
              <div class="flex flex-col gap-1.5">
                <p class="text-sm font-medium">{m.directives_demo_title()}</p>
                <DirectiveDemo actions={draftActions} intervalMs={parseIntervalMs()} />
              </div>
            {/if}
          </div>
        {/if}
      </div>
    </ScrollArea>
    <DialogFooter class="relative z-10 shrink-0 bg-popover">
      <Button variant="outline" onclick={() => (open = false)}>
        {m.directives_cancel()}
      </Button>
      {#if isEditing}
        <Button onclick={() => void handleSave()} disabled={saving}>
          {m.directives_save()}
        </Button>
      {:else}
        {#if step > 1}
          <Button variant="outline" onclick={() => (step -= 1)}>
            {m.directives_prev()}
          </Button>
        {/if}
        {#if step < 3}
          <Button onclick={() => void handleNext()} disabled={saving}>
            {m.directives_next()}
          </Button>
        {:else}
          <Button onclick={() => void handleSave()} disabled={saving}>
            {m.directives_save()}
          </Button>
        {/if}
      {/if}
    </DialogFooter>
  </DialogContent>
</Dialog>
