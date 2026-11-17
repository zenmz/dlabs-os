<!--
  Badge — label kecil uppercase (mis. "BACKEND"). Membungkus atom .dlabsos-badge*
  (app.css). `variant`: default | accent (brand) | success | warn | danger | neutral.
  Teks via prop `text` atau slot; atribut lain (mis. `title` untuk hint) via
  $$restProps. @dlabsos/ui.
-->
<script>
    export let variant = 'default'; // default | accent | success | warn | danger | neutral
    export let text = '';
</script>

<span
    class="dlabsos-badge"
    class:dlabsos-badge-accent={variant === 'accent'}
    class:dlabsos-badge-success={variant === 'success'}
    class:dlabsos-badge-warn={variant === 'warn'}
    class:dlabsos-badge-danger={variant === 'danger'}
    class:dlabsos-badge-neutral={variant === 'neutral'}
    {...$$restProps}
>
    {#if text}{text}{:else}<slot />{/if}
</span>
