<!--
  MediaPlayer — pemutar audio/video di atas plyr (dimuat lazy saat komponen tampil,
  jadi tak membebani chunk pemakai). Elemen native langsung bisa dipakai; plyr
  menyusul menambah kontrol bertema token. `kind` video|audio; `variant="voice"`
  kontrol ringkas untuk pesan suara (play, progres, durasi, kecepatan);
  `preload` none|metadata|auto; `poster` gambar sampul video. Event `play`/`ended`/`error`.
  @dlabsos/ui.
-->
<script>
    import { createEventDispatcher } from 'svelte';
    import plyrSprite from '/node_modules/plyr/dist/plyr.svg?url';

    export let src = '';
    export let kind = 'video'; // 'video' | 'audio'
    export let variant = 'default'; // 'default' | 'voice'
    export let preload = 'metadata';
    export let poster = '';
    let klass = '';
    export { klass as class };

    const dispatch = createEventDispatcher();
    const SPEEDS = [0.5, 0.75, 1, 1.25, 1.5, 2];

    function plyr(host) {
        let player = null;
        let alive = true;
        const mediaEl = host.querySelector('audio, video');
        Promise.all([import('plyr'), import('plyr/dist/plyr.css')]).then(([{ default: Plyr }]) => {
            if (!alive) return;
            player = new Plyr(mediaEl, {
                controls: controlsFor(),
                settings: ['speed'],
                speed: { selected: 1, options: SPEEDS },
                iconUrl: plyrSprite,
            });
        });
        return {
            destroy() {
                alive = false;
                player?.destroy();
            },
        };
    }

    function controlsFor() {
        if (kind === 'video') {
            return ['play-large', 'play', 'progress', 'current-time', 'duration', 'mute', 'volume', 'settings', 'pip', 'fullscreen'];
        }
        if (variant === 'voice') return ['play', 'progress', 'duration', 'settings'];
        return ['play', 'progress', 'current-time', 'duration', 'mute', 'volume', 'settings'];
    }
</script>

<div class="dlabsos-media {klass}" class:is-audio={kind === 'audio'} class:is-voice={variant === 'voice'}>
    {#key `${kind}:${variant}`}
        <div class="dlabsos-media-host" use:plyr>
            {#if kind === 'audio'}
                <audio
                    {src}
                    {preload}
                    controls
                    on:play={() => dispatch('play')}
                    on:ended={() => dispatch('ended')}
                    on:error={(e) => dispatch('error', e)}
                ></audio>
            {:else}
                <!-- svelte-ignore a11y_media_has_caption -->
                <video
                    {src}
                    {preload}
                    poster={poster || undefined}
                    controls
                    playsinline
                    on:play={() => dispatch('play')}
                    on:ended={() => dispatch('ended')}
                    on:error={(e) => dispatch('error', e)}
                ></video>
            {/if}
        </div>
    {/key}
</div>

<style>
    @layer dlabsos.components {
    .dlabsos-media {
        --plyr-color-main: var(--dlabsos-blue);
        --plyr-font-family: inherit;
        --plyr-font-size-base: var(--dlabsos-fs-sm);
        --plyr-font-size-small: var(--dlabsos-fs-xs);
        --plyr-control-radius: var(--dlabsos-radius-sm);
        --plyr-menu-background: var(--dlabsos-panel-bg-solid);
        --plyr-menu-color: var(--dlabsos-text);
        --plyr-menu-radius: var(--dlabsos-radius-md);
        --plyr-menu-shadow: var(--dlabsos-shadow-md);
        --plyr-tooltip-background: var(--dlabsos-panel-bg-solid);
        --plyr-tooltip-color: var(--dlabsos-text);
        --plyr-audio-controls-background: transparent;
        --plyr-audio-control-color: var(--dlabsos-text);
        --plyr-audio-control-color-hover: var(--dlabsos-text-on-accent);
        --plyr-audio-progress-buffered-background: var(--dlabsos-divider);
        --plyr-range-track-height: 0.25rem;
        width: 100%;
        min-width: 0;
        border-radius: var(--dlabsos-radius-md);
        overflow: hidden;
    }
    .dlabsos-media video { display: block; width: 100%; max-height: 100%; }
    .dlabsos-media audio { display: block; width: 100%; }
    .dlabsos-media.is-audio {
        border: 1px solid var(--dlabsos-panel-border);
        background: var(--dlabsos-panel-bg-muted);
        overflow: visible;
    }
    .dlabsos-media.is-voice {
        --plyr-control-spacing: 0.375rem;
        border: none;
        background: transparent;
        min-width: 14rem;
    }
    .dlabsos-media :global(.plyr) { border-radius: inherit; min-width: 0; }
    .dlabsos-media.is-audio :global(.plyr__controls) { padding: var(--dlabsos-space-1) var(--dlabsos-space-2); }
    }
</style>
