<script setup lang="ts">
import type { EpicContentTypes } from '~/epic/epiccms';
import type { PageData } from '~/epic/blocks';

const route = useRoute();
// Inside the editor the draft is loaded in the browser with the preview token.
const preview = computed(() => 'epic_preview' in route.query);
const path = computed(() => '/' + ([] as string[]).concat(route.params.slug ?? []).map(encodeURIComponent).join('/'));
const { data, error } = await useFetch<PageData<EpicContentTypes['page']>>('/api/page', {
  query: { path },
  immediate: !preview.value,
});
if (error.value) throw createError({ statusCode: error.value.statusCode ?? 500, statusMessage: error.value.statusMessage, fatal: true });
</script>

<template>
  <EpicPreview v-if="preview" />
  <template v-else-if="data">
    <h1 v-if="!data.content.body?.length">{{ data.content.title }}</h1>
    <EpicBlocks :blocks="data.content.body" :refs="data.references" />
  </template>
</template>
