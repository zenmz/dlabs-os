import { writable } from 'svelte/store';

// First-run onboarding — initial state from window.__DLABS_BOOT__; `onboarded=false` makes Desktop.svelte show WelcomeWizard.

const boot = (typeof window !== 'undefined' && window.__DLABS_BOOT__) || {};
const previewTour =
    typeof window !== 'undefined' && new URLSearchParams(window.location.search).get('tour') === '1';

export const onboarded = writable(boot.onboarded !== false);
export const featureTourOpen = writable(previewTour || boot.featureTourSeen !== true);

export function openFeatureTour() {
    featureTourOpen.set(true);
}

export function dismissFeatureTour() {
    featureTourOpen.set(false);
    if (typeof fetch === 'function') {
        fetch('/api/onboarding/tour-seen', {
            method: 'POST',
            headers: { 'Content-Type': 'application/json', Accept: 'application/json' },
        }).catch(() => {});
    }
}

// Save initial preferences (name + optional PIN) and mark onboarding done; theme/background are already set by their stores.
export async function completeOnboarding({ displayName, workspaceName, pin } = {}) {
    const res = await fetch('/api/onboarding/complete', {
        method: 'POST',
        headers: { 'Content-Type': 'application/json', Accept: 'application/json' },
        body: JSON.stringify({ displayName, workspaceName, pin: pin || null }),
    });
    if (!res.ok) throw new Error('Failed to complete onboarding');
    featureTourOpen.set(true);
    onboarded.set(true);
    return res.json();
}
