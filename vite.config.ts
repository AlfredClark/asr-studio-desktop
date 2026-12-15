import { paraglideVitePlugin } from "@inlang/paraglide-js";
import adapter from "@sveltejs/adapter-static";
import { sveltekit } from "@sveltejs/kit/vite";
import { vitePreprocess } from "@sveltejs/vite-plugin-svelte";
import tailwindcss from "@tailwindcss/vite";
import { defineConfig } from "vite";
import tauriConf from "./src-tauri/tauri.conf.json" with { type: "json" };
import pkg from "./package.json" with { type: "json" };

// 获取 TAURI_DEV_HOST
const host = process.env.TAURI_DEV_HOST;

// 参考：https://vite.dev/config/
export default defineConfig(async () => ({
  plugins: [
    tailwindcss(),
    await sveltekit({
      // 使用 vitePreprocess 支持 <style lang="postcss"> 或 <script lang="ts">
      preprocess: vitePreprocess(),
      // 使用适配器静态并回退到 index.html，将网站置于SPA模式
      adapter: adapter({
        fallback: "index.html",
      }),
      // 路径别名（#assets / #components / #libs）统一在 package.json 的 imports 字段声明
    }),
    paraglideVitePlugin({
      project: "./src/libs/i18n/project.inlang",
    }),
  ],

  define: {
    __APP_TAURI_CONF__: JSON.stringify(tauriConf),
    __APP_PKG__: JSON.stringify(pkg),
  },

  // 防止 Vite 清空终端屏幕，保留 Rust 编译输出日志
  clearScreen: false,

  server: {
    port: 1420,
    strictPort: true,
    host: host || false,
    ws: host ? { protocol: "ws", host, port: 1421 } : undefined,
    watch: { ignored: ["**/src-tauri/**"] },
  },

  // 路径别名由 package.json 的 imports 字段统一提供（Node subpath imports，Vite 原生解析），
  // 此处不要再复制一份，避免两处声明漂移
}));
