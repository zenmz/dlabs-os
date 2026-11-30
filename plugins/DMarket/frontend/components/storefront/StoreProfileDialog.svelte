<!-- StoreProfileDialog — modal to create or edit the local node's Store Profile (required before publishing/submitting apps). -->
<script>
    import { Button, Field, Input, Textarea } from '@dlabsos/ui';
    import { scopedT } from '@dlabsos/i18n';

    let { store, close } = $props();
    const t = scopedT('dmarket');

    let displayName = $state(store.ownProfile?.display_name ?? '');
    let description = $state(store.ownProfile?.description ?? '');
    let contactMethod = $state(store.ownProfile?.contact_method ?? '');

    async function submit() {
        if (!displayName.trim() || store.savingProfile) return;
        const saved = await store.saveStoreProfile({
            display_name: displayName.trim(),
            description: description.trim() || null,
            contact_method: contactMethod.trim() || null,
        });
        if (saved) close(saved);
    }
</script>

<div class="dm-profile-dlg">
    <Field label={$t('stores.profileName')} forId="dm-sp-name" required>
        <Input id="dm-sp-name" bind:value={displayName} placeholder="DLabs Studio" />
    </Field>

    <Field label={$t('stores.profileDesc')} forId="dm-sp-desc">
        <Textarea id="dm-sp-desc" rows={3} bind:value={description} placeholder={$t('stores.profileDescHint')} />
    </Field>

    <Field label={$t('stores.profileContact')} forId="dm-sp-contact">
        <Input id="dm-sp-contact" bind:value={contactMethod} placeholder="support@studio.example / @handle" />
    </Field>

    <div class="dlabsos-modal-actions">
        <Button type="button" on:click={() => close()}>{ $t('stores.cancel') }</Button>
        <Button type="submit" variant="primary" loading={store.savingProfile} disabled={displayName.trim().length < 2} on:click={submit}>
            {$t('stores.saveProfile')}
        </Button>
    </div>
</div>

<style>
    @layer dlabsos.components {
        .dm-profile-dlg { display: flex; flex-direction: column; gap: var(--dlabsos-space-3); min-width: 0; }
    }
</style>
