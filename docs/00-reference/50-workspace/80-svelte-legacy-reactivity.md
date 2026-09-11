# Reaktivitas Store Runes di Komponen Svelte Legacy-Mode

Komponen Svelte yang masih pakai sintaks legacy (`export let`, blok `$:`, bukan `$props()`/`$derived`/`$effect`) tetap boleh mengonsumsi store runes (mis. dari `plugins/{Nama}/frontend/*/lib/*.svelte.js` atau context). Tapi cara store itu **sampai** ke komponen menentukan apakah tampilannya ikut berubah saat store berubah — dan itu bukan hal yang bisa ditebak dari membaca source, harus dilihat dari kode hasil kompilasi (`compile(src, { generate: 'client' })`).

## Tiga pola, dua aman satu beku

1. **Store dari context/import, dibaca di blok `$:`** → **beku**. Dependency list blok `$:` (`$.legacy_pre_effect(deps, body)`) hasil analisis compiler hanya berisi variabel lokal/prop — handle store yang datang dari `getContext()` atau import langsung tidak pernah masuk situ, jadi blok itu tidak pernah dieksekusi ulang saat isi store berubah.

   ```js
   // BEKU — chat datang dari context, dibaca di $:
   const chat = getContext('chat');
   $: unread = chat.unreadCount; // tak pernah re-run saat chat.unreadCount berubah
   ```

2. **Store dilewatkan sebagai PROP** → **aman**, baik di `$:` maupun di template. Compiler mengiringi akses prop dengan `$.deep_read_state(handle())`, yang berlangganan ke isi store.

   ```svelte
   <!-- Parent.svelte -->
   <Child getChat={() => chat} />

   <!-- Child.svelte — aman, chat lewat prop -->
   <script>
     export let getChat;
     $: unread = getChat().unreadCount;
   </script>
   ```

3. **Di template**, pembacaan properti polos dari store context/import (`chat.messages`, `chat.convMeta.x`) terlacak normal. Yang beku adalah ekspresi yang **memanggil fungsi** dengan argumen dari state lokal (prop, `{#each}` item, dst) — compiler membungkusnya dengan `$.untrack(...)`.

   ```svelte
   {#each messages as m}
     <!-- BEKU — panggilan fungsi dengan argumen state lokal, dibungkus $.untrack -->
     {chat.blobStatus(m.file)}
   {/each}
   ```

Aturan 1 dan 3 adalah sumber bug yang sama-sama diam-diam: kode benar secara logika, state di store benar, hanya layar yang tidak pernah menyusul.

## Penjaga otomatis

`resources/js/__tests__/svelte-store-reaktivitas.test.js` (ikut skrip `test:js` di `package.json`) mengompilasi tiap komponen `.svelte` yang berpotensi memegang store (heuristik: memanggil `use*()` atau mengimpor dari `*.svelte.js`) lalu memeriksa kode hasil kompilasi untuk dua pola beku:

- ekspresi template yang dibungkus `$.untrack(() => handle.x)` dengan `handle` polos (bukan `handle().x` hasil prop),
- blok `$.legacy_pre_effect(deps, body)` yang body-nya menyentuh handle store tapi `deps` tidak menyebutnya.

Kalau merah, penjaga menyebut nama file dan pola persisnya. Perbaikannya: pindahkan komponen ke runes mode (`$props()`/`$derived()`/`$effect()`, `let` target `bind:` jadi `$state()`). Pengecualian yang memang disengaja ditandai komentar `// svelte-legacy-store-ok: <alasan>` di source file-nya.

## Efek yang menulis balik state yang sama

Kalau memindahkan ke `$effect()` dan efeknya memanggil fungsi baca-tulis state yang sama yang jadi dependency-nya, bungkus pemanggilan itu dengan `untrack()` dari `svelte`. Tanpa ini efek melacak tulisannya sendiri dan berputar (kejadian nyata: request berulang setiap ~30 ms akibat efek yang trigger ulang dirinya sendiri).

## Cara membuktikan perbaikan di runtime

Pemindaian kode hijau tidak cukup untuk membuktikan reaktivitas benar-benar jalan. Urutan uji yang valid: buka window/komponennya **dulu**, baru ubah datanya (mis. langsung di DB atau lewat aksi lain), lalu picu reload dari dalam UI yang sudah terbuka — nilai harus berubah **tanpa remount** komponen. Membuka window setelah data sudah benar dan melihat angka yang benar tidak membuktikan apa pun, karena mount awal selalu menghitung ulang dari nol, termasuk pada kode yang beku.
