<!--
  DlabsLogo — wordmark "iDLABS" resmi (resources/assets/logo-*.png). Theme-aware:
  logo-light (teks slate) di tema terang, logo-dark (teks putih) di tema gelap.
  Kedua versi ditumpuk & di-CROSSFADE via opacity (bukan display none) mengikuti
  body[data-theme] → pergantian tema HALUS. `height` = tinggi (rem/px), lebar
  auto jaga rasio. Import via @dlabsos/shared/DlabsLogo.
-->
<script>
    import logoLight from '../../../assets/logo-light.png';
    import logoDark from '../../../assets/logo-dark.png';

    export let height = '2rem';
    export let alt = 'DLabsOS';
</script>

<span class="dlabs-logo-wrap" style="height:{height}">
    <img class="dlabs-logo dlabs-logo-light" src={logoLight} {alt} />
    <img class="dlabs-logo dlabs-logo-dark" src={logoDark} alt="" aria-hidden="true" />
</span>

<style>
    .dlabs-logo-wrap {
        position: relative;
        display: inline-block;
    }

    .dlabs-logo {
        display: block;
        height: 100%;
        width: auto;
        transition: opacity 0.9s ease;
    }

    /* Versi terang di flow (menentukan lebar wrap); versi gelap ditumpuk pas di
       atasnya (rasio sama), di-crossfade lewat opacity. */
    .dlabs-logo-dark {
        position: absolute;
        inset: 0;
        opacity: 0;
    }

    :global(body[data-theme='dark']) .dlabs-logo-light {
        opacity: 0;
    }

    :global(body[data-theme='dark']) .dlabs-logo-dark {
        opacity: 1;
    }
</style>
