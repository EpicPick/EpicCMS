<script setup lang="ts">
const props = defineProps<{ error: { statusCode: number } }>();
</script>

<template>
  <header class="site-header"><a href="/">Exemple Nuxt</a></header>
  <main>
    <section class="text">
      <h1>{{ props.error.statusCode === 404 ? 'Page introuvable' : 'Erreur' }}</h1>
      <p v-if="props.error.statusCode === 404">Cette page n’existe pas ou n’est pas publiée.</p>
    </section>
  </main>
</template>
