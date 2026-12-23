import { createPinia } from "pinia";
import { createApp } from "vue";
import App from "@/App.vue";
import StorageRecovery from "@/components/common/StorageRecovery.vue";
import { isTauriRuntime, tauriInvoke } from "@/api/tauri";
import "@/styles/theme.css";

async function start() {
  const pending = isTauriRuntime() && await tauriInvoke<boolean>("storage_pending");
  const app = createApp(pending ? StorageRecovery : App);
  app.use(createPinia());
  app.mount("#app");
  if (!pending) {
    window.addEventListener("kurobox-cleanup-interrupted", event => {
      app.unmount();
      createApp(StorageRecovery, { reason: (event as CustomEvent<string>).detail }).mount("#app");
    }, { once: true });
  }
}
void start().catch(e => {
  document.querySelector("#app")!.textContent = "无法检查应用数据，请重新启动。" + String(e);
});
