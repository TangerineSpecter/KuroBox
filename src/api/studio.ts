import { onBeforeUnmount, ref } from "vue";
import { tauriInvoke, tauriListen } from "./tauri";
import type { ContentTag } from "@/types/media";

export interface StudioStatus {
  tags: ContentTag[];
  installed: boolean;
  encoder: boolean;
  bytes: number;
  history: string[];
  loaded: string | null;
  done: boolean;
  manual: boolean | null;
}
interface Reply { message: string; key: string; errors: string[] }
export type Action = "original" | "raw" | "preview" | "paint" | "manual" | "folder" |
  "save" | "photos" | "adjacent" | "install" | "import" | "remove" | "clear";

let serial = Date.now();
export function useStudio(id: number | null) {
  const status = ref<StudioStatus>();
  const busy = ref(false);
  const message = ref("");
  const errors = ref<string[]>([]);
  let job = 0;
  let disposed = false;
  async function refresh() {
    try {
      const value = await tauriInvoke<StudioStatus>("studio_status", { id });
      if (!disposed) status.value = value;
    } catch (e) { message.value = String(e); }
  }
  function cancel() {
    if (busy.value) void tauriInvoke("studio_cancel", { job });
  }
  onBeforeUnmount(() => {
    disposed = true;
    cancel();
  });
  async function run(action: Action, args: Record<string, unknown> = {}) {
    if (busy.value || disposed) return;
    busy.value = true;
    job = ++serial;
    message.value = "正在准备…";
    errors.value = [];
    let stop: (() => void) | undefined;
    try {
      stop = await tauriListen<[number, string, number]>("studio-progress", ([key, label, fraction]) => {
        if (key === job) message.value = fraction < 0 ? label : label + " " + Math.round(fraction * 100) + "%";
      });
      if (disposed) return;
      const reply = await tauriInvoke<Reply>("studio_run", {
        request: { ids: id ? [id] : [], ...args, job, action }
      });
      message.value = reply.message;
      errors.value = reply.errors;
      return reply;
    } catch (e) {
      message.value = String(e);
    } finally {
      stop?.();
      if (!disposed) await refresh();
      busy.value = false;
    }
  }
  return { status, message, errors, refresh, run, busy, cancel };
}
