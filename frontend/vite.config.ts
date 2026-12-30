import { defineConfig } from "vite";
import react from "@vitejs/plugin-react";
import tailwindcss from "@tailwindcss/vite";
import { fileURLToPath } from "node:url";

function cleanZodRollupComments() {
  return {
    name: "clean-zod-rollup-comments",
    enforce: "pre" as const,
    transform(code: string, id: string) {
      if (!id.includes("/node_modules/") || !id.includes("/zod@")) return null;
      const cleaned = code
        .replace(/^\/\/ Wrapped in a `@__PURE__` IIFE:.*\r?\n/m, "")
        .replace(/^\/\*\* Anchors a pattern source\.[\s\S]*?\*\/\r?\n/m, "");
      return cleaned === code ? null : { code: cleaned, map: null };
    },
  };
}

export default defineConfig({
  plugins: [cleanZodRollupComments(), tailwindcss(), react()],
  resolve: {
    alias: {
      "@": fileURLToPath(new URL("./src", import.meta.url)),
    },
  },
  build: {
    rollupOptions: {
      output: {
        manualChunks(id) {
          if (!id.includes("/node_modules/")) return;
          if (id.includes("/react-router/") || id.includes("/react-router-dom/")) {
            return "router-vendor";
          }
          if (id.includes("/@tanstack/")) return "tanstack-vendor";
          if (id.includes("/@radix-ui/") || id.includes("/cmdk/")) return "ui-vendor";
          if (
            id.includes("/zod@") ||
            id.includes("/react-hook-form@") ||
            id.includes("/@hookform/")
          ) {
            return "forms-vendor";
          }
        },
      },
    },
  },
});
