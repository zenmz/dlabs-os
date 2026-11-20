import { writable } from 'svelte/store';

// First-run onboarding — initial state from window.__DLABS_BOOT__; `onboarded=false` makes Desktop.svelte show WelcomeWizard.

const boot = (typeof window !== 'undefined' && window.__DLABS_BOOT__) || {};

export const onboarded = writable(boot.onboarded !== false);

// Save initial preferences (name + optional PIN) and mark onboarding done; theme/background are already set by their stores.
export async function completeOnboarding({ displayName, workspaceName, pin } = {}) {
    const res = await fetch('/api/onboarding/complete', {
        method: 'POST',
        headers: { 'Content-Type': 'application/json', Accept: 'application/json' },
        body: JSON.stringify({ displayName, workspaceName, pin: pin || null }),
    });
    if (!res.ok) throw new Error('Failed to complete onboarding');
    onboarded.set(true);
    return res.json();
}
