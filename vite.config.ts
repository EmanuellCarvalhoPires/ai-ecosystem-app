import { defineConfig } from "vitest/config";
import react from "@vitejs/plugin-react";

// A interface fica em ui/. O Vite gera ui/dist, que o Tauri embute no app.
export default defineConfig({
  root: "ui",
  plugins: [react()],
  clearScreen: false,
  server: { port: 1420, strictPort: true },
  build: { outDir: "dist", emptyOutDir: true, target: "es2022" },
  test: { include: ["src/**/*.test.ts", "src/**/*.test.tsx"], environment: "node" },
});
