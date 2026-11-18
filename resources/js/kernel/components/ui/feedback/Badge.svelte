<!--
  Badge — label kecil uppercase (mis. "BACKEND"). Membungkus atom .dlabsos-badge*
  (app.css). `variant`: default | accent (brand) | success | warn | danger | neutral | count.
  `count` = pill bulat kecil berisi angka untuk ditempel di ikon (posisi absolut oleh konsumen).
  Teks via prop `text` atau slot; atribut lain (mis. `title` untuk hint) via
  $$restProps. @dlabsos/ui.
-->
<script>
    export let variant = 'default'; // default | accent | success | warn | danger | neutral | count
    export let text = '';
</script>

<span
    class="dlabsos-badge"
    class:dlabsos-badge-accent={variant === 'accent'}
    class:dlabsos-badge-success={variant === 'success'}
    class:dlabsos-badge-warn={variant === 'warn'}
    class:dlabsos-badge-danger={variant === 'danger'}
    class:dlabsos-badge-neutral={variant === 'neutral'}
    class:dlabsos-badge-count={variant === 'count'}
    {...$$restProps}
>
    {#if text}{text}{:else}<slot />{/if}
</span>
