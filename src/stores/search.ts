import { defineStore } from "pinia";
import { ref } from "vue";
import {
  fetchOcrIndexStatus,
  fetchSemanticTextStatus,
  invokeHybridSearch,
  invokeManageSemanticText,
  invokeStartOcrBackfill
} from "@/api/commands";
import { isTauriRuntime } from "@/api/tauri";
import { useLibraryStore } from "@/stores/library";
import type {
  OcrIndexStatusDto,
  SearchHitDto,
  SearchMode,
  SearchResponseDto,
  TextModelStatusDto
} from "@/types/media";

const HISTORY_KEY = "kurobox_search_history_v1";

function loadHistory(): string[] {
  try {
    const raw = localStorage.getItem(HISTORY_KEY);
    const parsed = raw ? JSON.parse(raw) : [];
    return Array.isArray(parsed) ? parsed.filter((s) => typeof s === "string").slice(0, 8) : [];
  } catch {
    return [];
  }
}

function saveHistory(items: string[]) {
  try {
    localStorage.setItem(HISTORY_KEY, JSON.stringify(items.slice(0, 8)));
  } catch {
    // ignore storage errors
  }
}

export const useSearchStore = defineStore("search", () => {
  const active = ref(false);
  const query = ref("");
  const mode = ref<SearchMode>("hybrid");
  const mediaType = ref<"all" | "image" | "video" | "screenshot">("all");
  const loading = ref(false);
  const error = ref<string | null>(null);
  const response = ref<SearchResponseDto | null>(null);
  const history = ref<string[]>(loadHistory());

  const ocrStatus = ref<OcrIndexStatusDto>({
    totalImages: 0,
    indexedCount: 0,
    withTextCount: 0,
    pendingLocalCount: 0
  });
  const textModelStatus = ref<TextModelStatusDto>({
    installed: false,
    imageIndexReady: false,
    imageIndexedCount: 0,
    vocabSize: 0,
    releaseUrl: ""
  });
  const textModelBusy = ref(false);
  const ocrBackfillBusy = ref(false);
  const focusToken = ref(0);

  let searchSeq = 0;

  function requestFocusInput() {
    focusToken.value += 1;
  }

  function pushHistory(q: string) {
    const trimmed = q.trim();
    if (!trimmed) return;
    history.value = [trimmed, ...history.value.filter((item) => item !== trimmed)].slice(0, 8);
    saveHistory(history.value);
  }

  function clearHistory() {
    history.value = [];
    saveHistory([]);
  }

  function closeSearch() {
    active.value = false;
    error.value = null;
  }

  async function refreshStatuses() {
    if (!isTauriRuntime()) return;
    try {
      const [ocr, text] = await Promise.all([
        fetchOcrIndexStatus(),
        fetchSemanticTextStatus()
      ]);
      ocrStatus.value = ocr;
      textModelStatus.value = text;
    } catch {
      // ignore initial status errors
    }
  }

  async function executeSearch(customQuery?: string, customMode?: SearchMode) {
    if (customQuery !== undefined) {
      query.value = customQuery;
    }
    if (customMode !== undefined) {
      mode.value = customMode;
    }
    const q = query.value.trim();
    if (!q) {
      active.value = false;
      response.value = null;
      return;
    }
    active.value = true;
    loading.value = true;
    error.value = null;
    pushHistory(q);
    const seq = ++searchSeq;

    try {
      if (!isTauriRuntime()) {
        // 浏览器演示模式本地模糊匹配
        const library = useLibraryStore();
        const lower = q.toLowerCase();
        const hits: SearchHitDto[] = library.galleryAssets
          .filter((a) => {
            const hay = `${a.filename} ${a.ocrSummary ?? ""} ${a.utilityReason ?? ""} ${(a.contentTags ?? []).join(" ")}`.toLowerCase();
            return hay.includes(lower);
          })
          .map((asset, idx) => ({
            asset,
            score: 1 / (idx + 1),
            matchSource: asset.ocrSummary?.toLowerCase().includes(lower) ? "ocr" : "filename",
            matchedSources: [asset.ocrSummary?.toLowerCase().includes(lower) ? "ocr" : "filename"],
            ocrSnippet: asset.ocrSummary ?? null,
            semanticSimilarity: null
          }));
        if (seq !== searchSeq) return;
        response.value = {
          query: q,
          mode: mode.value,
          hits,
          total: hits.length,
          elapsedMs: 4,
          parsedFilters: [],
          semanticAvailable: false,
          semanticUsed: false,
          ocrIndexedCount: library.galleryAssets.length,
          ocrTotalImages: library.galleryAssets.length
        };
      } else {
        const res = await invokeHybridSearch({
          query: q,
          mode: mode.value,
          limit: 160,
          mediaType: mediaType.value
        });
        if (seq !== searchSeq) return;
        response.value = res;
        ocrStatus.value = {
          ...ocrStatus.value,
          indexedCount: res.ocrIndexedCount,
          totalImages: res.ocrTotalImages
        };
      }
    } catch (e) {
      if (seq !== searchSeq) return;
      error.value = e instanceof Error ? e.message : String(e);
    } finally {
      if (seq === searchSeq) {
        loading.value = false;
      }
    }
  }

  function removeHitsByAssetIds(ids: number[]) {
    if (!response.value || !ids.length) return;
    const set = new Set(ids);
    const nextHits = response.value.hits.filter((h) => !set.has(h.asset.id));
    response.value = {
      ...response.value,
      hits: nextHits,
      total: nextHits.length
    };
  }

  async function startOcrBackfill(screenshotsOnly = false) {
    const library = useLibraryStore();
    if (!isTauriRuntime() || ocrBackfillBusy.value) return;
    ocrBackfillBusy.value = true;
    try {
      const next = await invokeStartOcrBackfill(screenshotsOnly);
      ocrStatus.value = next;
      if (active.value && response.value) {
        response.value = {
          ...response.value,
          ocrIndexedCount: next.indexedCount,
          ocrTotalImages: next.totalImages
        };
      }
      library.showToast(`图内文字索引已更新（累计 ${next.indexedCount} 张，含文字 ${next.withTextCount} 张）`);
    } catch (e) {
      library.showToast(e instanceof Error ? e.message : String(e));
    } finally {
      ocrBackfillBusy.value = false;
      await refreshStatuses();
    }
  }

  async function manageTextModel(action: "download" | "import" | "remove", directory?: string) {
    const library = useLibraryStore();
    if (!isTauriRuntime() || textModelBusy.value) return;
    textModelBusy.value = true;
    try {
      const next = await invokeManageSemanticText(action, directory);
      textModelStatus.value = next;
      if (active.value && response.value) {
        response.value = {
          ...response.value,
          semanticAvailable: next.installed && next.imageIndexReady
        };
      }
      if (action === "remove") {
        library.showToast("已卸载自然语言搜图包");
      } else if (action === "download" && !next.installed) {
        library.showToast("已取消下载");
      } else {
        library.showToast("自然语言搜图包已就绪，可直接用中文或英文搜画面内容");
      }
    } catch (e) {
      const msg = e instanceof Error ? e.message : String(e);
      library.showToast(msg);
    } finally {
      textModelBusy.value = false;
      await refreshStatuses();
    }
  }

  return {
    active,
    query,
    mode,
    mediaType,
    loading,
    error,
    response,
    history,
    ocrStatus,
    textModelStatus,
    textModelBusy,
    ocrBackfillBusy,
    focusToken,
    requestFocusInput,
    clearHistory,
    closeSearch,
    refreshStatuses,
    executeSearch,
    removeHitsByAssetIds,
    startOcrBackfill,
    manageTextModel
  };
});
