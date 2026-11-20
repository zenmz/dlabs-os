# DChat cards

How DChat renders chat cards and how other packages ask it to send one (`ctx.args.share`). Read when adding a card kind or touching `RegisteredCard.svelte`/`lib/card.js`. Package offers: [`20-package-transfer.md`](20-package-transfer.md).

## Rendering

Non-package-offer cards render via the kernel card registry (`@dlabsos/kernel/lib/cardRegistry.js`); the owning package declares its kind in `frontend/cards.js` ([contract](../../docs/00-reference/50-workspace/00-desktop-kernel.md#registry-kartu-chat-frontendcardsjs)).

- `lib/card.js` `parseCard` accepts `dchat.package-offer`, `dnode.package-offer`, or kind `/^[a-z0-9-]{1,64}\.[a-z0-9-]{1,64}$/` without consulting the registry. `ref` rule `/^[A-Za-z0-9_:-]{1,120}$/` is fixed because old peers reject violations.
- `MessageBubble.svelte` sends package-offer kinds to `PackageOfferCard`, others to `RegisteredCard.svelte`: waits for registry `ready()`, `resolve(kind)`, checks the owner's license gate, loads catalog + component, mounts in `<svelte:boundary>` with `{kind, ref, peer, t, apiBase}`.

| Condition | Stub |
|---|---|
| kind unresolved (package absent from `/api/plugins`, incl. `headless`) | "Card from package {slug} (not installed)" |
| owner's `license.status()` disallows | "(license required)" + "Open {slug}" (the owner's window starts the trial, never the card) |
| component missing or throws | "failed to load" |

- `peer` is the author as claimed by the CRDT doc; never use it for authorization.
- List preview uses the owner's catalog kind label, else "Card {slug}"; registry loads in the background after boot.
- Old DChat peers see raw sentinel text.

## Sharing (`ctx.args.share`)

```js
ctx.openWindow({
    pluginSlug: 'dchat',
    instanceKey: 'share:' + nonce,
    title: 'Share to chat',
    args: { share: { kind, ref, nonce } },
});
```

- `kind`/`ref` must pass `parseCard`; `nonce` = 16-64 hex chars, new per click. Invalid: "This share request is not valid".
- **Share mode is decided by `instanceKey`** starting with `share:`. An open share window replaces its request on `ctx.window.onArgs`. Other DChat windows receiving `args.share` stay normal and drop it with `ctx.window.setArgs()`. Only a request via `onArgs` opens a window; one in a saved layout is dropped (every tab mounts it, which would duplicate windows).
- Light view: loads only identity and contacts (read-only, no localStorage writes, no join-all, no `surfaceOfflineDocs`); lists only **direct** conversations (`sendCard` needs a 1:1 topic); joins only the chosen one; no call signals, no read marks, no daemon events.
- **Only the main window answers calls**; the kernel notifier (`kernel/lib/callWindow.js`) counts only it.
- After `sendCard` succeeds the nonce goes to `dchatv2.shared` (last 200), toast "Sent to {name}", `ctx.window.close()`. A recorded nonce shows "Already shared" and closes without resending.
- DChat windows coexist (main, share, peer map): `main.js` keeps an instance per container; kernel 1.5.0 passes the container to `unmount`.
