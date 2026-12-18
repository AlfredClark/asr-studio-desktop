<script lang="ts">
  // 根布局只注入全局样式并透传页面：主窗口全局副作用集中在 (main) 壳层，
  // 独立悬浮指示窗走 /indicator，不挂载主窗口的配置水合、事件监听与错误边界。
  import type { Snippet } from "svelte";
  import "./layout.css";

  const { children }: { children: Snippet } = $props();
</script>

{@render children()}
