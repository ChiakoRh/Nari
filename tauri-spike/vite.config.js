// SPDX-License-Identifier: GPL-3.0-or-later

import react from "@vitejs/plugin-react";

export default {
  plugins: [react()],
  clearScreen: false,
  server: { port: 1420, strictPort: true },
  build: { target: "chrome110", outDir: "dist" },
};
