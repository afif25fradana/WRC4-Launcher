import { defineConfig } from "vite";

export default defineConfig(({ mode }) => {
  const isDev = mode === "development";
  return {
    clearScreen: false,
    envPrefix: ["VITE_", "TAURI_ENV_"],
    server: {
      host: "127.0.0.1",
      port: 5173,
      strictPort: true,
      watch: {
        ignored: ["**/src-tauri/**"],
      },
    },
    build: {
      target: "chrome105",
      minify: !isDev,
      sourcemap: isDev,
      assetsInlineLimit: 0,
    },
  };
});
