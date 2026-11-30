<script lang="ts">
  import Card from '../lib/components/Card.svelte';
  import { t } from '../lib/i18n/i18n.svelte';
</script>

<div class="page">
  <h1>{t('support.title')}</h1>
  <Card>
    <p>{t('support.body')}</p>
    <p class="muted">{t('support.linkSoon')}</p>
  </Card>
</div>

<style>
  .page {
    display: flex;
    flex-direction: column;
    gap: 20px;
    max-width: 640px;
  }
  h1 {
    font-size: 22px;
    font-weight: 600;
  }
  .muted {
    margin-top: 10px;
    color: var(--muted);
  }
</style>
