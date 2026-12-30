import { defineConfig } from 'vite';
import react from '@vitejs/plugin-react';
import tailwindcss from '@tailwindcss/vite';
import { viteSingleFile } from 'vite-plugin-singlefile';

// 打包為單一自包含 index.html，由 App.rc 直接嵌入 EasySmartInputSettings.exe，
// 達成零散檔發佈與開窗零延遲離線載入。
export default defineConfig({
  plugins: [react(), tailwindcss(), viteSingleFile()],
  build: {
    outDir: 'dist',
    assetsInlineLimit: 100000000,
    cssCodeSplit: false,
    minify: 'esbuild',
  },
});
