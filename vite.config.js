export default {
  clearScreen: false,
  server: {
    port: 1437,
    strictPort: true,
    watch: { ignored: ['**/target/**', '**/crates/**', '**/src-tauri/**', '**/tests/**'] },
  },
  build: { target: 'esnext', chunkSizeWarningLimit: 2000 },
};
