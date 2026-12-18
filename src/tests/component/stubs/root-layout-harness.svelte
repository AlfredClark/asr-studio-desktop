<script lang="ts">
  // 布局回归探针：真实主窗口壳层包裹真实外观 hook，按钮做未落盘的字重预览。
  import MainLayout from "../../../routes/(main)/+layout.svelte";
  import { fontState, setFontWeight } from "#libs/hooks/appearance.svelte";
</script>

<MainLayout>
  <button onclick={() => setFontWeight(500, false)}>preview-500</button>
  <span data-testid="weight">{fontState.weight}</span>
</MainLayout>
