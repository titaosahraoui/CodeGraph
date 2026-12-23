import react from "@astrojs/react";
import { defineConfig } from "astro/config";

export default defineConfig({
  site: "https://maintrail.vercel.app",
  integrations: [react()],
  // The default drops the space at a line break before a link or bold text.
  compressHTML: true,
  vite: {
    resolve: {
      // The Demo draws with the app's own components in ../src. They must use this folder's packages:
      // the website is installed and deployed without the app's.
      dedupe: ["react", "react-dom", "@xyflow/react", "elkjs", "@vscode/codicons"],
    },
    server: { fs: { allow: [".."] } },
  },
});
