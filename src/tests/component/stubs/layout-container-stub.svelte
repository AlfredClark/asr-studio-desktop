<script lang="ts">
  // 主窗口布局测试替身：跳过真实布局容器（依赖路由与动态加载），仅透传页面内容。
  import type { Snippet } from "svelte";

  let { children }: { children: Snippet } = $props();
</script>

{@render children()}
