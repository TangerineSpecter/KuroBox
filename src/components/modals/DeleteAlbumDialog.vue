<script setup lang="ts">
import { nextTick, ref } from "vue";
import { deletePhotoKitAlbum, previewAlbumDeletion } from "@/api/commands";
import { useLibraryStore } from "@/stores/library";
import { useCleanupStore } from "@/stores/cleanup";
import type { PhotoKitAlbumDto } from "@/types/media";

const library = useLibraryStore();
const cleanup = useCleanupStore();
const dialog = ref<HTMLDialogElement>();
const cancelButton = ref<HTMLButtonElement>();
const album = ref<PhotoKitAlbumDto>();
const includeAssets = ref(false);
const confirming = ref(false);
const busy = ref(false);
const error = ref("");
let snapshot: string[] | null = null;

function open(target: PhotoKitAlbumDto) {
  if (!target.canDelete || busy.value) return;
  album.value = target;
  includeAssets.value = false;
  resetStep();
  dialog.value?.showModal();
}

function resetStep() {
  confirming.value = false;
  snapshot = null;
  error.value = "";
}

async function review() {
  if (busy.value || !album.value) return;
  busy.value = true;
  error.value = "";
  try {
    snapshot = includeAssets.value ? await previewAlbumDeletion(album.value.localId) : null;
    if (snapshot && (!snapshot.length || snapshot.length !== album.value.assetCount)) {
      error.value = "相册内容已变化，请取消并刷新相册列表。";
      return;
    }
    confirming.value = true;
  } catch (err) {
    error.value = String(err);
  } finally {
    busy.value = false;
    await nextTick();
    cancelButton.value?.focus();
  }
}

async function remove(event: MouseEvent) {
  if (event.detail > 1) return;
  const target = album.value;
  if (!target || !confirming.value || busy.value || includeAssets.value !== !!snapshot) return;
  busy.value = true;
  let warning: string | null;
  try {
    warning = await deletePhotoKitAlbum(target, snapshot);
  } catch (err) {
    busy.value = false;
    resetStep();
    error.value = String(err);
    return;
  }
  library.photoKitAlbums = library.photoKitAlbums.filter(a => a.localId !== target.localId);
  await library.refreshFromBackend(true);
  if (includeAssets.value) await cleanup.refreshSwipeDeck();
  busy.value = false;
  dialog.value?.close();
  library.showToast(warning || (includeAssets.value
    ? `已删除相册及 ${target.assetCount} 项内容`
    : "已删除相册，照片和视频已保留"));
}

defineExpose({ open });
</script>

<template>
  <dialog
    ref="dialog"
    aria-labelledby="deleteAlbumTitle"
    class="m-auto w-[420px] rounded-[18px] bg-[var(--card-light)] p-5 text-[var(--ink-primary)] shadow-xl backdrop:bg-black/40"
    @cancel="busy && $event.preventDefault()"
    @close="album = undefined; resetStep()"
  >
    <h2 id="deleteAlbumTitle" class="text-[17px] font-bold">
      {{ !confirming ? "删除相册" : includeAssets ? "确认删除相册及全部内容？" : "确认仅删除相册？" }}
    </h2>
    <p class="my-3 break-all text-sm font-bold">「{{ album?.title }}」 · {{ album?.assetCount }} 项</p>
    <fieldset v-if="!confirming" :disabled="busy" class="grid gap-2">
      <label v-for="choice in [false, true]" :key="String(choice)"
        class="flex cursor-pointer items-start gap-2 rounded-xl border border-[var(--card-border)] p-3 has-checked:border-[var(--accent-red)]">
        <input v-model="includeAssets" type="radio" name="deleteScope" :value="choice" class="scope-radio" />
        <span class="text-sm font-semibold">
          {{ choice ? "删除相册及全部内容" : "仅删除相册" }}
          <span class="mt-1 block text-xs leading-5 font-normal">
            {{ choice ? "从系统图库删除照片和视频，其他相册中的同一项目也会消失。" : "照片和视频保留在系统图库和其他相册中。" }}
          </span>
        </span>
      </label>
    </fieldset>
    <p v-else-if="includeAssets" class="text-sm leading-6 text-[var(--accent-red-dark)]">
      将从系统图库删除这 {{ album?.assetCount }} 项照片和视频，其他相册中的同一项目也会消失。若已开启 iCloud 照片，删除会同步到其他设备。
    </p>
    <p v-else class="text-sm">仅移除这个相册，全部照片和视频都会保留。</p>
    <p v-if="error" role="alert" class="mt-3 text-sm text-[var(--accent-red)]">{{ error }}</p>
    <div class="mt-5 flex justify-end gap-2 text-[13px] font-semibold">
      <button ref="cancelButton" type="button" :disabled="busy" @click="dialog?.close()">取消</button>
      <button v-if="confirming" type="button" :disabled="busy" @click="resetStep">上一步</button>
      <button v-if="confirming" type="button" :disabled="busy" class="bg-[var(--accent-red)] text-white" @click="remove($event)">
        {{ busy ? "正在删除…" : includeAssets ? "删除相册及内容" : "仅删除相册" }}
      </button>
      <button v-else type="button" :disabled="busy" class="bg-[var(--card-dark)] text-white" @click="review">
        {{ busy ? "正在核对…" : "下一步" }}
      </button>
    </div>
  </dialog>
</template>

<style scoped>
.scope-radio {
  appearance: none;
  flex: none;
  width: 13px;
  height: 13px;
  margin-top: 4px;
  border: 1.5px solid var(--ink-muted);
  border-radius: 50%;
  outline: none;
  cursor: inherit;
}

.scope-radio:checked {
  border: 4px solid var(--accent-red);
}

label:has(.scope-radio:focus-visible) {
  outline: 2px solid var(--accent-red);
  outline-offset: 2px;
}

@media (forced-colors: active) {
  .scope-radio {
    appearance: auto;
  }
}

button {
  border-radius: 10px;
  padding: 8px 12px;
  cursor: pointer;
}
button:disabled {
  opacity: 0.6;
  cursor: wait;
}
</style>
