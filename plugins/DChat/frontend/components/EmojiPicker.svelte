<script>
    // Lightweight emoji picker (no dependencies): categories + search. Emits 'pick'.
    import { createEventDispatcher } from 'svelte';
    import { Icon } from '@dlabsos/ui';
    import { scopedT } from '@dlabsos/i18n';
    const t = scopedT('dchat');
    const dispatch = createEventDispatcher();

    const CATS = [
        { key: 'smiley', icon: '😀', list: '😀 😃 😄 😁 😆 😅 😂 🤣 🙂 🙃 😉 😊 😇 🥰 😍 🤩 😘 😗 😚 😙 😋 😛 😜 🤪 😝 🤗 🤔 🤨 😐 😑 😶 🙄 😏 😣 😥 😮 😯 😪 😫 🥱 😴 😌 😛 🤤 😓 😔 😕 🙁 ☹️ 😖 😞 😟 😢 😭 😤 😠 😡 🤬 🤯 😳 🥵 🥶 😱 😨 😰 😥 🤝 🙏' },
        { key: 'gesture', icon: '👍', list: '👍 👎 👌 🤌 🤏 ✌️ 🤞 🫰 🤟 🤘 🤙 👈 👉 👆 👇 ☝️ ✋ 🤚 🖐️ 🖖 👋 🤝 🙏 ✍️ 💪 🦾 👏 🙌 👐 🤲 🫶 ❤️ 🧡 💛 💚 💙 💜 🖤 🤍 🤎 💔 ❤️‍🔥 💯 💢 💥 ✨ ⭐ 🌟 🔥 🎉 🎊' },
        { key: 'object', icon: '📎', list: '📱 💻 ⌨️ 🖥️ 🖱️ 💾 📀 📷 🎥 📞 ☎️ 📟 📠 🔋 🔌 💡 🔦 📎 📌 📍 ✂️ 📁 📂 🗂️ 📅 📆 📇 📊 📈 📉 📄 📃 📑 🔒 🔓 🔑 🔨 🛠️ ⚙️ 🧰 🧲 ✅ ❌ ❓ ❗ ⚠️ 🔔 🔕 ⏰ ⏳ 🎯' },
        { key: 'nature', icon: '🌿', list: '🐶 🐱 🐭 🐹 🐰 🦊 🐻 🐼 🐨 🐯 🦁 🐮 🐷 🐸 🐵 🐔 🐧 🐦 🦆 🦉 🌸 🌷 🌹 🌻 🌼 🌿 🍀 🍃 🌱 🌳 🌲 🌴 🌵 ☀️ 🌙 ⭐ ☁️ ⛅ 🌧️ ⛈️ ❄️ 🔥 💧 🌊 🍎 🍕 🍔 ☕ 🍺' },
    ];

    let cat = 0;
    let q = '';

    $: emojis = (q.trim()
        ? CATS.flatMap((c) => c.list.split(' '))
        : CATS[cat].list.split(' ')
    ).filter(Boolean);
</script>

<div class="ep">
    <div class="ep-search"><Icon name="search" size={12} /><input placeholder={$t('ui.emoji.search')} bind:value={q} /></div>
    <div class="ep-grid">
        {#each emojis as e}
            <button class="ep-e" on:click={() => dispatch('pick', e)} title={e}>{e}</button>
        {/each}
    </div>
    {#if !q.trim()}
        <div class="ep-cats">
            {#each CATS as c, i}
                <button class="ep-cat" class:on={cat === i} on:click={() => (cat = i)} aria-label={c.key}>{c.icon}</button>
            {/each}
        </div>
    {/if}
</div>

<style>
    @layer dlabsos.components {
        .ep {
            width: 260px; background: var(--dlabsos-panel-bg); border: 1px solid var(--dlabsos-surface-border);
            border-radius: var(--dlabsos-radius-md); box-shadow: var(--dlabsos-shadow-lg); overflow: hidden;
            display: flex; flex-direction: column;
        }
        .ep-search {
            display: flex; align-items: center; gap: 0.4rem; padding: 0.4rem 0.6rem;
            border-bottom: 1px solid var(--dlabsos-surface-border); color: var(--dlabsos-text-muted);
        }
        .ep-search input { flex: 1; border: none; background: transparent; color: var(--dlabsos-text); outline: none; font-size: 0.85rem; }
        .ep-grid { display: grid; grid-template-columns: repeat(8, 1fr); gap: 1px; padding: 0.35rem; max-height: 200px; overflow-y: auto; }
        .ep-e { border: none; background: transparent; cursor: pointer; font-size: 1.2rem; padding: 3px; border-radius: var(--dlabsos-radius-sm); line-height: 1.4; }
        .ep-e:hover { background: var(--dlabsos-surface-soft); }
        .ep-cats { display: flex; border-top: 1px solid var(--dlabsos-surface-border); }
        .ep-cat { flex: 1; border: none; background: transparent; cursor: pointer; font-size: 1.1rem; padding: 0.35rem; }
        .ep-cat.on { background: var(--dlabsos-surface-soft); }
    }
</style>
