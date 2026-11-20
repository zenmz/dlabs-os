// Cards in a conversation: a package offer travels as a TEXT SENTINEL on the ordinary message path, not as a new value shape in the CRDT doc.
// The reason is not tidiness: `msg:` values have two shapes already held by MailboxMessageFoldListener and old-version peers. A third shape would fold to empty text on the mailbox path (tab closed) and to an empty bubble on old peers, both without error. The sentinel degrades honestly: whoever does not recognize it sees the text.
// Only the POINTER `{kind, ref}` travels. The card content is read from `GET /api/plugins/dchat/jobs/{ref}` on each machine; a doc value is written by a peer, so it is a claim, not proof.

const PREFIX = 'dlabsos:card:';
const REF = /^[A-Za-z0-9_:-]{1,120}$/;
// Kind of any package, so a card whose package is not installed here still parses as a card.
const KIND = /^[a-z0-9-]{1,64}\.[a-z0-9-]{1,64}$/;

export const PACKAGE_OFFER = 'dchat.package-offer';

// Offers stored in the transcript before this feature moved to DChat use their old package prefix; still recognized, otherwise their history would turn into raw text.
const KINDS = new Set([PACKAGE_OFFER, 'dnode.package-offer']);

export function isPackageOffer(kind) {
    return KINDS.has(kind);
}

export function isCardKind(kind) {
    return KINDS.has(kind) || (typeof kind === 'string' && KIND.test(kind));
}

export function isCardRef(ref) {
    return typeof ref === 'string' && REF.test(ref);
}

/** {kind,ref} → message text sent over the ordinary message path. */
export function encodeCard({ kind, ref }) {
    return PREFIX + JSON.stringify({ kind, ref });
}

/** Message text → {kind,ref} or null (not a card / corrupt / unknown kind). */
export function parseCard(text) {
    if (typeof text !== 'string' || !text.startsWith(PREFIX)) return null;
    try {
        const p = JSON.parse(text.slice(PREFIX.length));
        if (isCardKind(p?.kind) && REF.test(String(p?.ref ?? ''))) {
            return { kind: p.kind, ref: String(p.ref) };
        }
    } catch (_) {}
    return null;
}

/** Conversation-list preview: the owner's label when it resolves, otherwise a generic label naming the package. */
export function cardPreview(card, { labelFor, ownerOf, t }) {
    if (isPackageOffer(card.kind)) return t('offer.kind');
    return labelFor(card.kind) ?? t('card.generic', { slug: ownerOf(card.kind) ?? card.kind });
}
