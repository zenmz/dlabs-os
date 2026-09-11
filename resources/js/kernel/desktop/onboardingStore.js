import { writable } from 'svelte/store';

// Onboarding first-run — state awal dari window.__DLABS_BOOT__ (di-inline
// DesktopController). `onboarded=false` → Desktop.svelte menampilkan
// WelcomeWizard alih-alih desktop/lock.

const boot = (typeof window !== 'undefined' && window.__DLABS_BOOT__) || {};

export const onboarded = writable(boot.onboarded !== false);

// Simpan preferensi awal (nama + PIN opsional) & tandai onboarding selesai.
// Tema/background sudah di-set frontend via store masing-masing (setTheme/
// setBackground), jadi tak dikirim ulang di sini.
export async function completeOnboarding({ displayName, workspaceName, pin } = {}) {
    const res = await fetch('/api/onboarding/complete', {
        method: 'POST',
        headers: { 'Content-Type': 'application/json', Accept: 'application/json' },
        body: JSON.stringify({ displayName, workspaceName, pin: pin || null }),
    });
    if (!res.ok) throw new Error('Gagal menyelesaikan onboarding');
    onboarded.set(true);
    return res.json();
}
