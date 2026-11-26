# DChat: search messages across all conversations (F5)

Status 2026-11-24: built and pushed to `main` (`c6308c8`). The owner accepted Q1 and Q2 on 2026-11-23.

Differences from the plan:

- The thread search now uses the same rule as the sidebar (`lib/search.js`), otherwise a file name result would open on "0 results".
- Mentions match by name, so the first limit in §5 no longer applies.
- `stores/index.js` passes a translator to the contacts store. Without it `senderName()` returned the raw key `store.you` for own messages, in results and in reply quotes.

## 1. Request

F5 in `20261120-dchat-optimization-and-features.md` §3: "Cross-conversation search. Search covers only the open thread." The owner asked to analyse F5 on 2026-11-23.

The user types in the sidebar search box and also finds messages, not only conversation names. Clicking a result opens that conversation filtered to the same words. Screen touched: the DChat sidebar.

## 2. Already in place

- Sidebar search filters conversations by title or peer id: `view.search` → `conversations.filterConversations(search, tab)` (`components/Sidebar.svelte:62`, `:135-143`; `stores/conversations.svelte.js:83-96`).
- In-thread search: `view.chatSearchOpen` + `view.chatQuery` → `threadRows()` keeps only matching messages and counts them (`stores/conversations.svelte.js:104-125`, `components/ChatMain.svelte:29-35`).
- Every joined conversation's whole history is already in memory (`byTopic`), loaded at boot by `joinAllKnown()`. O3 (lazy history) is deferred, so a search needs no extra fetch.

## 3. Scope

- **a. Copies:** two searches exist (sidebar by name, thread by text). The new message search reuses the thread search for the jump, so there is no third matching rule to keep in step.
- **b. Data:** none. No DB, no wire change, no daemon call.
- **c. Other services:** none.
- **d. Permissions/menu:** none; the existing search box.
- **e. Wording:** proposed below.

Files:

- `lib/search.js` (new, pure: `matchMessage(m, q)`, `snippetAround(text, q, radius)`) + `lib/__tests__/search.test.js`
- `stores/conversations.svelte.js` (`searchMessages(query, limit)`)
- `stores/view.svelte.js` (`openSearchResult(conv, query)`)
- `components/Sidebar.svelte` (a "Pesan" section under the conversation list)
- `lang/*.json`; `10-messaging.md`; scenario in `dchat-test-scenarios.yml`

## 4. Plan

1. **Match.** From 2 characters, case-insensitive, on the message text and on file names. Skipped: system lines, deleted, locked, invites, cards (their text is an internal sentinel) and group key rotations (already kept out of the list). Same rule as the thread search for plain text.
2. **Results.** Newest first, at most 50, across every conversation in the list. Each row: conversation avatar and title, "sender: snippet" with the match in the middle, relative time. A conversation name match still shows above, as today.
3. **Jump.** Clicking a result opens the conversation with the thread search open and the same query, so the matching messages are listed there. No scroll-to-message in this step.
4. **Docs and scenario.** `10-messaging.md` gets a Search line; scenario `fitur-cari-semua-percakapan`.

Proposed strings (id / en): "Pesan" / "Messages"; "Tidak ada pesan yang cocok." / "No messages match."; "50 pesan terbaru yang cocok" / "Newest 50 matching messages" when capped.

Test: search a word that appears in two conversations; both show under "Pesan"; clicking one opens it with the search filled.

## 5. Limits

- Mentions are stored as `@[endpoint_id]`, so searching a person's name does not find a mention of them; the thread search behaves the same today.
- Conversations whose history has not finished loading at boot are missing from the results until it lands.

Not in this plan: scrolling to and highlighting the exact message, searching inside files, searching other people's names in mentions.

## 6. Open questions

- **Q1.** Results cap at 50 newest. Proposed: yes.
- **Q2.** The jump reuses the thread search instead of scrolling to the one message. Proposed: yes for this step; scroll-to-message can follow.
