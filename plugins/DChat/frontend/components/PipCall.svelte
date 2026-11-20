<script>
    // PiP video call content (passed to ctx.ui.pip.show; chrome/position/drag belong to the kernel PipHost). Video plays the same MediaStream as CallPanel.
    // The hang-up button really ends the call. Video is muted ON PURPOSE (audio stays with the mounted CallPanel).
    import { Icon } from '@dlabsos/ui';
    import { scopedT } from '@dlabsos/i18n';
    const t = scopedT('dchat');

    export let stream = null;
    export let peerName = '';
    export let voice = false;
    export let onHangup = () => {};
    export let onExpand = null;

    let videoEl;
    $: if (videoEl) videoEl.srcObject = stream;
    $: initial = (peerName || '?').trim().charAt(0).toUpperCase() || '?';
</script>

<div class="dcv-pip">
    {#if voice}
        <div class="dcv-pip-voice"><span class="dcv-pip-avatar">{initial}</span></div>
    {:else}
        <video bind:this={videoEl} autoplay playsinline muted></video>
    {/if}
    {#if onExpand}
        <button class="dcv-pip-expand" type="button" title={$t('ui.call.expand')} aria-label={$t('ui.call.expand')} on:click={onExpand}></button>
    {/if}
    <div class="dcv-pip-meta">
        <span class="dcv-pip-name">{peerName}</span>
        <button class="dcv-pip-hangup" type="button" title={$t('ui.pip.hangup')} aria-label={$t('ui.pip.hangup')} on:click={onHangup}>
            <Icon name="phone-off" size={14} />
        </button>
    </div>
</div>

<style>
    @layer dlabsos.components {
        /* Fixed dark stage (not theme-aware): video overlay. */
        .dcv-pip { position: relative; width: 100%; aspect-ratio: 4 / 3; background: #000; }
        .dcv-pip video { width: 100%; height: 100%; object-fit: cover; display: block; }
        .dcv-pip-voice { width: 100%; height: 100%; display: grid; place-items: center; background: radial-gradient(circle at 50% 40%, #1a1a1a, #000); }
        .dcv-pip-avatar {
            width: 46px; height: 46px; border-radius: var(--dlabsos-radius-full); display: grid; place-items: center;
            font-size: 1.3rem; font-weight: 700; color: #fff; background: rgb(var(--dlabsos-blue-rgb) / 0.85); /* #fff = teks pada aksen */
        }
        .dcv-pip-meta {
            position: absolute; left: 0; right: 0; bottom: 0; display: flex; align-items: center; justify-content: space-between;
            padding: 0.35rem 0.5rem; background: linear-gradient(to top, rgb(0 0 0 / 0.7), transparent);
        }
        .dcv-pip-name { color: #fff; font-size: 0.75rem; font-weight: 600; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
        .dcv-pip-hangup {
            display: inline-flex; align-items: center; justify-content: center; width: 1.8rem; height: 1.8rem;
            border-radius: var(--dlabsos-radius-full); border: none; background: var(--dlabsos-danger); color: #fff; cursor: pointer; flex-shrink: 0;
        }
        .dcv-pip-hangup:hover { filter: brightness(1.1); }
        .dcv-pip-expand { position: absolute; inset: 0 0 2.5rem 0; border: none; background: transparent; cursor: pointer; }
    }
</style>
