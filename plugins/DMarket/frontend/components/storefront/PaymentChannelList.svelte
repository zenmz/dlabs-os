<!-- Payment channels signed into a VendorOffer; QRIS images are pulled from the seller node by blob id. Optional single selection for the report-payment dialog. -->
<script>
    import { Thumbnail } from '@dlabsos/ui';
    import { scopedT } from '@dlabsos/i18n';
    import { resolveAssetUrl } from '../../lib/format.js';

    export let channels = [];
    export let apiBase;
    export let peer = null;
    export let selectable = false;
    export let selected = null;

    const t = scopedT('dmarket');

    const keyOf = (c) => `${c.kind}:${c.label}`;
</script>

<ul class="dm-channels" role={selectable ? 'radiogroup' : undefined}>
    {#each channels as channel (keyOf(channel))}
        <li class="dm-channel" class:selected={selectable && selected && keyOf(selected) === keyOf(channel)}>
            {#if selectable}
                <label class="dm-channel-pick">
                    <input type="radio" name="dm-pay-channel" checked={selected && keyOf(selected) === keyOf(channel)} on:change={() => (selected = channel)} />
                    <span class="dm-channel-kind">{$t(`channels.kind.${channel.kind}`)}</span>
                    <span class="dm-channel-label">{channel.label}</span>
                </label>
            {:else}
                <div class="dm-channel-pick">
                    <span class="dm-channel-kind">{$t(`channels.kind.${channel.kind}`)}</span>
                    <span class="dm-channel-label">{channel.label}</span>
                </div>
            {/if}
            {#if channel.kind === 'qris' && channel.qris_blob_id}
                <div class="dm-channel-qris">
                    <Thumbnail src={resolveAssetUrl(apiBase, null, channel.qris_blob_id, peer)} alt={$t('channels.qrisAlt')} fit="contain" />
                </div>
            {:else if channel.account_number}
                <p class="dm-channel-number">{channel.account_number}</p>
            {/if}
            {#if channel.account_name}
                <p class="dm-channel-meta">{$t('channels.accountName')}: {channel.account_name}</p>
            {/if}
            {#if channel.note}
                <p class="dm-channel-meta">{channel.note}</p>
            {/if}
        </li>
    {/each}
</ul>

<style>
    @layer dlabsos.components {
        .dm-channels { list-style: none; margin: 0; padding: 0; display: grid; grid-template-columns: repeat(auto-fill, minmax(11rem, 1fr)); gap: var(--dlabsos-space-2); }
        .dm-channel { display: flex; flex-direction: column; gap: var(--dlabsos-space-1); padding: var(--dlabsos-space-2) var(--dlabsos-space-3); border: 1px solid var(--dlabsos-divider); border-radius: var(--dlabsos-radius-md); }
        .dm-channel.selected { border-color: var(--dlabsos-blue); }
        .dm-channel-pick { display: flex; align-items: center; gap: var(--dlabsos-space-2); font-size: var(--dlabsos-fs-sm); }
        .dm-channel-kind { font-weight: 600; color: var(--dlabsos-text); }
        .dm-channel-label { color: var(--dlabsos-text-muted); }
        .dm-channel-number { margin: 0; font-size: var(--dlabsos-fs-md); color: var(--dlabsos-text); user-select: all; }
        .dm-channel-meta { margin: 0; font-size: var(--dlabsos-fs-xs); color: var(--dlabsos-text-muted); }
        .dm-channel-qris { max-width: 9rem; }
    }
</style>
