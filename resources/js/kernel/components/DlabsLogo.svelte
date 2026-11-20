<!--
  DlabsLogo — official "iDLABS" wordmark (resources/assets/logo-*.png), theme-aware: light logo on light theme, dark logo on dark.
  Both versions are stacked and crossfaded via opacity following body[data-theme]. `height` (rem/px), width auto keeps the ratio. Import via @dlabsos/shared/DlabsLogo.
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

    /* The light version is in flow (sets the wrap width); the dark one is stacked on top and crossfaded via opacity. */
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
