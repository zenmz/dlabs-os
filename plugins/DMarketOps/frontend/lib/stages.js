// stagesFor — memetakan SigningRequest -> item <Timeline> 3 tahap tetap
// (Diajukan / Ditinjau Root Council / Cert terbit). Sepupu status.js (label
// StatusText); di sini fokusnya menggambarkan ALUR, bukan status tunggal.

function formatDateTime(iso) {
    return new Date(iso).toLocaleString('id-ID', { dateStyle: 'medium', timeStyle: 'short' });
}

export function stagesFor(request) {
    const submitted = {
        title: 'Diajukan',
        time: formatDateTime(request.created_at),
        description: 'Key operational signer sudah dibuat & terenkripsi di mesin ini.',
        variant: 'success',
    };

    if (request.status === 'pending') {
        return [
            submitted,
            {
                title: 'Ditinjau Root Council',
                time: 'menunggu',
                description: 'Perlu tanda tangan threshold root di DMarket Governance.',
                variant: 'default',
            },
            { title: 'Cert terbit', time: '—', variant: 'muted' },
        ];
    }

    if (request.status === 'issued') {
        return [
            { ...submitted, variant: 'success' },
            { title: 'Ditinjau Root Council', time: 'selesai', variant: 'success' },
            {
                title: 'Cert terbit',
                time: `event ${request.result?.event_hash?.slice(0, 12) ?? ''}…`,
                variant: 'success',
            },
        ];
    }

    // failed
    return [
        { ...submitted, variant: 'success' },
        { title: 'Ditinjau Root Council', time: 'selesai', variant: 'default' },
        { title: 'Gagal terbit', time: request.error_message ?? '', variant: 'danger' },
    ];
}
