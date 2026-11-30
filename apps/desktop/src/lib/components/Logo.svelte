<script lang="ts">
  let { size = 32 }: { size?: number } = $props();
</script>

<!-- "Diamond ring" eclipse mark. Decorative: the app name is always shown next to it. -->
<svg width={size} height={size} viewBox="0 0 96 96" aria-hidden="true">
  <rect width="96" height="96" rx="22" fill="var(--surface-2)" />
  <circle cx="48" cy="48" r="27" fill="var(--corona)" />
  <circle cx="48" cy="48" r="24.5" fill="var(--flare)" />
  <circle cx="50.5" cy="49.5" r="24" fill="var(--void)" />
  <circle cx="67" cy="29" r="5" fill="var(--halo)" />
</svg>
