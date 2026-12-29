<script lang="ts">
  // 服务控制面板（右栏）：只做滚动容器与各设置区块组合；
  // 状态徽标、引擎/输出/快捷键/文本设置分别由对应区块组件维护。
  import { ScrollArea } from "#components/shadcn-svelte/scroll-area";
  import ServiceEngineRows from "./service-engine-rows.svelte";
  import ServiceOutputRows from "./service-output-rows.svelte";
  import ServiceShortcutRows from "./service-shortcut-rows.svelte";
  import ServiceStatusActions from "./service-status-actions.svelte";
  import ServiceTextRows from "./service-text-rows.svelte";
</script>

<ScrollArea class="h-full">
  <div class="flex flex-col gap-2 p-4">
    <ServiceStatusActions />
    <ServiceEngineRows />
    <ServiceOutputRows />
    <ServiceShortcutRows />
    <ServiceTextRows />
    <!-- 下方留空：将来新增设置直接往下加行 -->
    <div class="min-h-4 flex-1"></div>
  </div>
</ScrollArea>
