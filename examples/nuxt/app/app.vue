<script setup lang="ts">
import '../../framework-theme.css';
import type { publishedTheme } from '../../framework-theme';

const { data: theme } = await useFetch<Awaited<ReturnType<typeof publishedTheme>>>('/api/theme');
useHead(() => ({
  htmlAttrs: { class: theme.value?.classes, style: theme.value?.style },
}));
</script>

<template>
  <header class="site-header"><NuxtLink to="/">Exemple Nuxt</NuxtLink></header>
  <main><NuxtPage /></main>
  <footer class="site-footer">Contenus servis par EpicCMS</footer>
</template>
