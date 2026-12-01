<script lang="ts">
  import { onMount } from 'svelte';

  let {
    title,
    body,
    confirmLabel,
    cancelLabel,
    onconfirm,
    oncancel,
  }: {
    title: string;
    body: string;
    confirmLabel: string;
    cancelLabel: string;
    onconfirm: () => void;
    oncancel: () => void;
  } = $props();

  let dialog: HTMLDialogElement;

  // Native modal dialog: focus trap, Esc to cancel and inert background for free.
  onMount(() => dialog.showModal());
</script>

<dialog
  bind:this={dialog}
  aria-labelledby="confirm-title"
  aria-describedby="confirm-body"
  oncancel={(e) => {
    e.preventDefault();
    oncancel();
  }}
>
  <h2 id="confirm-title">{title}</h2>
  <p id="confirm-body">{body}</p>
  <div class="buttons">
    <!-- svelte-ignore a11y_autofocus -->
    <button type="button" class="cancel" autofocus onclick={oncancel}>{cancelLabel}</button>
    <button type="button" class="danger" onclick={onconfirm}>{confirmLabel}</button>
  </div>
</dialog>

<style>
  dialog {
    max-width: 460px;
    padding: 22px 24px;
    border: 1px solid var(--line);
    border-radius: var(--radius-lg);
    background: var(--surface-2);
    color: var(--text);
  }
  dialog::backdrop {
    background: rgba(7, 8, 13, 0.7);
  }
  h2 {
    font-size: 17px;
    font-weight: 600;
  }
  p {
    margin-top: 10px;
    color: var(--muted);
  }
  .buttons {
    display: flex;
    justify-content: flex-end;
    gap: 10px;
    margin-top: 20px;
  }
  button {
    padding: 7px 16px;
    border-radius: var(--radius-sm);
    font-weight: 500;
    cursor: pointer;
  }
  .cancel {
    border: 1px solid var(--line);
    background: var(--surface-3);
  }
  .danger {
    border: 0;
    background: var(--danger);
    color: #fff;
  }
</style>
