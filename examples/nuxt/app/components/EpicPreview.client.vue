<script setup lang="ts">
// Incremental preview: re-renders from editor snapshots without reloading.
import { nextTick, onMounted, ref, shallowRef, watch } from 'vue';
import { EPIC_SCHEMA_VERSIONS, type EpicContentTypes } from '~/epic/epiccms';
import { renderers, type PageData } from '~/epic/blocks';

type Data = PageData<EpicContentTypes['page']>;
interface Ctx { fetchDraft(): Promise<{ data: Data }> }
interface Bridge { refresh(): void }

const { public: { epiccms } } = useRuntimeConfig();
const data = ref<Data | null>(null);
const bridge = shallowRef<Bridge | null>(null);

onMounted(async () => {
  // The SDK is served by EpicCMS itself: no npm dependency, same version as the editor.
  const sdk = await import(/* @vite-ignore */ `${epiccms.url}/sdk/preview-bridge.js`);
  const site = sdk.createEpicCMS({ space: epiccms.space, components: { ...renderers, site_theme: true }, versions: { ...EPIC_SCHEMA_VERSIONS, site_theme: [1] } });
  bridge.value = site.preview({
    cmsOrigin: epiccms.url,
    incremental: true,
    framework: 'nuxt',
    async onInit(ctx: Ctx) {
      data.value = (await ctx.fetchDraft()).data;
    },
    async onContentUpdated(doc: { fields: Data['content'] }, payload: { saved: boolean }, ctx: Ctx) {
      if (data.value) data.value = { ...data.value, content: doc.fields };
      // Newly picked assets are resolved once the draft is saved.
      if (payload.saved && data.value) data.value = { ...data.value, references: (await ctx.fetchDraft()).data.references };
    },
  });
});
watch(data, () => nextTick(() => bridge.value?.refresh()));
</script>

<template>
  <p v-if="!data" class="loading">Connexion à l’éditeur…</p>
  <EpicBlocks v-else :blocks="data.content.body" :refs="data.references" />
</template>
