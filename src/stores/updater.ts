import { computed, ref } from "vue";
import { defineStore } from "pinia";
import { getVersion } from "@tauri-apps/api/app";
import { Channel } from "@tauri-apps/api/core";
import { isTauriRuntime, openExternalUrl, tauriInvoke } from "@/api/tauri";
import { useLibraryStore } from "./library";
import { useCleanupStore } from "./cleanup";
import { useSettingsStore } from "./settings";
import { useLightboxStore } from "./lightbox";

interface Release { version: string; notes: string }
type Progress =
  | { stage: "downloading"; received: number; total?: number }
  | { stage: "verifying" | "installing" };

const releases = "https://github.com/TangerineSpecter/KuroBox/releases";
const interval = 6 * 60 * 60 * 1000;

export const useUpdaterStore = defineStore("updater", () => {
  const library = useLibraryStore();
  const cleanup = useCleanupStore();
  const settings = useSettingsStore();
  const lightbox = useLightboxStore();
  const current = ref("");
  const automatic = ref(localStorage.getItem("updates.auto") !== "off");
  const release = ref<Release>();
  const message = ref("");
  const checking = ref(false);
  const progress = ref<Progress>();
  const busy = computed(() => checking.value || !!progress.value);
  const blocked = computed(() => library.scanProgress.isRunning || settings.semanticBusy ||
    cleanup.savingReview || cleanup.modalOpen || settings.scanSourceModalOpen || lightbox.isOpen);
  let timer: number | undefined;
  let notified = "";

  function stop() {
    window.clearTimeout(timer);
  }

  function schedule(delay: number) {
    stop();
    if (!automatic.value || !isTauriRuntime()) return;
    timer = window.setTimeout(() => {
      void check(false);
      schedule(interval);
    }, delay);
  }

  function start() {
    if (!isTauriRuntime()) return;
    void getVersion().then(v => { current.value = v; });
    schedule(8000);
  }

  function toggle() {
    automatic.value = !automatic.value;
    localStorage.setItem("updates.auto", automatic.value ? "on" : "off");
    schedule(8000);
  }

  async function check(manual = true) {
    if (busy.value || !isTauriRuntime()) return;
    checking.value = true;
    if (manual) message.value = "";
    try {
      const next = await tauriInvoke<Release | null>("check_update");
      if (!next) {
        release.value = undefined;
        if (manual) message.value = "已是最新版本";
        return;
      }
      if (!manual && (!automatic.value || notified === next.version ||
        localStorage.getItem("updates.ignored") === next.version)) return;
      notified = next.version;
      message.value = "";
      release.value = next;
      if (manual) settings.closeSettings();
    } catch (err) {
      if (manual) message.value = String(err);
    } finally {
      checking.value = false;
    }
  }

  function dismiss() {
    if (!release.value || progress.value) return;
    localStorage.setItem("updates.ignored", release.value.version);
    release.value = undefined;
    message.value = "";
  }

  async function install() {
    if (!release.value || blocked.value || busy.value) return;
    const channel = new Channel<Progress>();
    channel.onmessage = value => { progress.value = value; };
    progress.value = { stage: "downloading", received: 0 };
    message.value = "";
    try {
      await tauriInvoke("install_update", { version: release.value.version, progress: channel });
    } catch (err) {
      message.value = String(err);
      progress.value = undefined;
    }
  }

  async function openRelease() {
    const path = release.value ? "/tag/v" + encodeURIComponent(release.value.version) : "/latest";
    try {
      await openExternalUrl(releases + path);
    } catch (err) {
      message.value = "无法打开发布页：" + String(err);
    }
  }

  return { current, automatic, release, message, checking, progress, busy, blocked,
    start, stop, toggle, check, dismiss, install, openRelease };
});
