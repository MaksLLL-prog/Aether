<script lang="ts">
  import { onMount } from 'svelte';
  import { listen } from '@tauri-apps/api/event';
  import {
    api,
    type Bookmark,
    type HistoryItem,
    type DownloadItem,
  } from '../lib/api';
  import {
    BookMarked,
    History,
    Download,
    Search,
    Trash2,
    Globe,
    FolderOpen,
    File,
    Loader,
    CircleAlert,
    Check,
  } from 'lucide-svelte';

  type Page = 'bookmarks' | 'history' | 'downloads';
  const page = (document.body.dataset.page ?? 'history') as Page;

  const titles: Record<Page, string> = {
    bookmarks: 'Закладки',
    history: 'История',
    downloads: 'Загрузки',
  };
  document.title = `${titles[page]} · Aether`;

  let q = $state('');
  let bookmarks = $state<Bookmark[]>([]);
  let history = $state<HistoryItem[]>([]);
  let downloads = $state<DownloadItem[]>([]);
  let armed = $state(false); // двухэтапное подтверждение очистки
  let error = $state('');

  async function load() {
    try {
      if (page === 'bookmarks') bookmarks = await api.listBookmarks(q);
      else if (page === 'history') history = await api.listHistory(q);
      else downloads = await api.listDownloads();
    } catch (e) {
      error = String(e);
    }
  }

  $effect(() => {
    q;
    const t = setTimeout(load, 120);
    return () => clearTimeout(t);
  });

  onMount(() => {
    const off = listen('downloads-changed', load);
    return () => {
      off.then((f) => f());
    };
  });

  function go(url: string) {
    location.href = url;
  }

  function host(url: string): string {
    try {
      return new URL(url).hostname;
    } catch {
      return url;
    }
  }

  function day(ts: number): string {
    const d = new Date(ts * 1000);
    const today = new Date();
    const y = new Date();
    y.setDate(today.getDate() - 1);
    if (d.toDateString() === today.toDateString()) return 'Сегодня';
    if (d.toDateString() === y.toDateString()) return 'Вчера';
    return d.toLocaleDateString('ru', { day: 'numeric', month: 'long', year: 'numeric' });
  }

  function clock(ts: number): string {
    return new Date(ts * 1000).toLocaleTimeString('ru', { hour: '2-digit', minute: '2-digit' });
  }

  function bytes(n: number): string {
    if (!n) return '';
    const u = ['Б', 'КБ', 'МБ', 'ГБ'];
    let i = 0;
    let v = n;
    while (v >= 1024 && i < u.length - 1) {
      v /= 1024;
      i++;
    }
    return `${v.toFixed(v < 10 && i > 0 ? 1 : 0)} ${u[i]}`;
  }

  function groups<T>(items: T[], ts: (x: T) => number): { label: string; items: T[] }[] {
    const out: { label: string; items: T[] }[] = [];
    for (const it of items) {
      const label = day(ts(it));
      const last = out[out.length - 1];
      if (last && last.label === label) last.items.push(it);
      else out.push({ label, items: [it] });
    }
    return out;
  }

  const historyGroups = $derived(groups(history, (h) => h.last_visit));
  const downloadGroups = $derived(groups(downloads, (d) => d.started));

  async function run(p: Promise<unknown>) {
    try {
      await p;
      error = '';
    } catch (e) {
      error = String(e);
    }
    await load();
  }

  async function clearAll() {
    if (!armed) {
      armed = true;
      setTimeout(() => (armed = false), 3500);
      return;
    }
    armed = false;
    await run(page === 'history' ? api.clearHistory() : api.clearDownloads());
  }
</script>

<div class="shell">
  <nav>
    <div class="brand">Aether</div>
    <a href="bookmarks.html" class:on={page === 'bookmarks'}><BookMarked size={16} /> Закладки</a>
    <a href="history.html" class:on={page === 'history'}><History size={16} /> История</a>
    <a href="downloads.html" class:on={page === 'downloads'}><Download size={16} /> Загрузки</a>
    <p class="note">Данные хранятся только на этом устройстве. В приватных вкладках история и загрузки не записываются.</p>
  </nav>

  <main>
    <header>
      <h1>{titles[page]}</h1>
      {#if page !== 'downloads'}
        <label class="search">
          <Search size={15} />
          <input bind:value={q} placeholder="Поиск" spellcheck="false" autocomplete="off" />
        </label>
      {/if}
      {#if page === 'history' || page === 'downloads'}
        <button class="clear" class:armed onclick={clearAll}>
          <Trash2 size={15} />
          {armed ? 'Точно очистить?' : page === 'history' ? 'Очистить историю' : 'Очистить список'}
        </button>
      {/if}
    </header>

    {#if error}<div class="err"><CircleAlert size={15} /> {error}</div>{/if}

    {#if page === 'bookmarks'}
      {#each bookmarks as b (b.id)}
        <div class="row">
          <button class="main" onclick={() => go(b.url)}>
            <span class="ico"><Globe size={16} /></span>
            <span class="t">{b.title || b.url}</span>
            <span class="u">{host(b.url)}</span>
          </button>
          <button class="del" aria-label="Удалить" title="Удалить" onclick={() => run(api.deleteBookmark(b.id))}>
            <Trash2 size={15} />
          </button>
        </div>
      {:else}
        <p class="empty">{q ? 'Ничего не найдено' : 'Пока нет закладок. Нажмите ★ в адресной строке или Ctrl+D.'}</p>
      {/each}
    {:else if page === 'history'}
      {#each historyGroups as g (g.label)}
        <h2>{g.label}</h2>
        {#each g.items as h (h.url)}
          <div class="row">
            <span class="time">{clock(h.last_visit)}</span>
            <button class="main" onclick={() => go(h.url)}>
              <span class="ico"><Globe size={16} /></span>
              <span class="t">{h.title || h.url}</span>
              <span class="u">{host(h.url)}</span>
            </button>
            <button class="del" aria-label="Удалить" title="Удалить" onclick={() => run(api.deleteHistory(h.url))}>
              <Trash2 size={15} />
            </button>
          </div>
        {/each}
      {:else}
        <p class="empty">{q ? 'Ничего не найдено' : 'История пуста'}</p>
      {/each}
    {:else}
      {#each downloadGroups as g (g.label)}
        <h2>{g.label}</h2>
        {#each g.items as d (d.id)}
          <div class="row">
            <span class="time">{clock(d.started)}</span>
            <button class="main" disabled={d.state !== 'done'} onclick={() => run(api.openDownload(d.id))}>
              <span class="ico">
                {#if d.state === 'progress'}<Loader size={16} class="spin" />
                {:else if d.state === 'failed'}<CircleAlert size={16} />
                {:else}<File size={16} />{/if}
              </span>
              <span class="t">{d.filename}</span>
              <span class="u">
                {#if d.state === 'progress'}Загружается…
                {:else if d.state === 'failed'}Ошибка загрузки
                {:else}<Check size={12} /> {bytes(d.size)} · {host(d.url)}{/if}
              </span>
            </button>
            {#if d.state === 'done'}
              <button class="del" aria-label="Показать в папке" title="Показать в папке" onclick={() => run(api.revealDownload(d.id))}>
                <FolderOpen size={15} />
              </button>
            {/if}
            <button class="del" aria-label="Убрать из списка" title="Убрать из списка (файл останется)" onclick={() => run(api.deleteDownload(d.id))}>
              <Trash2 size={15} />
            </button>
          </div>
        {/each}
      {:else}
        <p class="empty">Загрузок нет</p>
      {/each}
    {/if}
  </main>
</div>

<style>
  .shell {
    display: grid;
    grid-template-columns: 220px 1fr;
    height: 100vh;
    background: var(--bg);
  }
  nav {
    display: flex;
    flex-direction: column;
    gap: 2px;
    padding: 22px 12px;
    border-right: 1px solid var(--line);
  }
  .brand {
    padding: 0 12px 18px;
    font-size: 18px;
    font-weight: 600;
    letter-spacing: -0.02em;
  }
  nav a {
    display: flex;
    align-items: center;
    gap: 10px;
    padding: 9px 12px;
    border-radius: 10px;
    color: var(--muted);
    text-decoration: none;
    transition: background 0.12s, color 0.12s;
  }
  nav a:hover {
    background: var(--hover);
    color: var(--text);
  }
  nav a.on {
    background: var(--surface);
    color: var(--text);
  }
  .note {
    margin: auto 12px 0;
    color: var(--muted);
    font-size: 12px;
    line-height: 1.5;
  }
  main {
    height: 100vh;
    overflow-y: auto;
    padding: 24px 40px 60px;
  }
  header {
    display: flex;
    align-items: center;
    gap: 12px;
    margin-bottom: 18px;
  }
  h1 {
    flex: 1;
    margin: 0;
    font-size: 22px;
    font-weight: 600;
    letter-spacing: -0.02em;
  }
  h2 {
    margin: 22px 0 6px;
    font-size: 12px;
    font-weight: 600;
    letter-spacing: 0.04em;
    text-transform: uppercase;
    color: var(--muted);
  }
  .search {
    display: flex;
    align-items: center;
    gap: 8px;
    width: 260px;
    height: 34px;
    padding: 0 14px;
    border-radius: 999px;
    background: var(--surface);
    border: 1px solid var(--line);
    color: var(--muted);
  }
  .search:focus-within {
    border-color: var(--accent);
  }
  .search input {
    flex: 1;
    min-width: 0;
    border: 0;
    outline: 0;
    background: transparent;
    color: var(--text);
    font: inherit;
    user-select: text;
  }
  .clear {
    display: flex;
    align-items: center;
    gap: 8px;
    height: 34px;
    padding: 0 14px;
    border-radius: 999px;
    color: var(--muted);
    border: 1px solid var(--line);
    transition: background 0.12s, color 0.12s;
  }
  .clear:hover {
    background: var(--hover);
    color: var(--text);
  }
  .clear.armed {
    color: #fff;
    background: #d6455d;
    border-color: transparent;
  }
  .row {
    display: flex;
    align-items: center;
    gap: 6px;
    border-radius: 10px;
  }
  .row:hover {
    background: var(--hover);
  }
  .time {
    width: 48px;
    padding-left: 10px;
    color: var(--muted);
    font-size: 12px;
    font-variant-numeric: tabular-nums;
  }
  .main {
    flex: 1;
    min-width: 0;
    display: flex;
    align-items: center;
    gap: 12px;
    padding: 9px 10px;
    text-align: left;
  }
  .main:disabled {
    cursor: default;
  }
  .ico {
    display: grid;
    place-items: center;
    width: 28px;
    height: 28px;
    flex: none;
    border-radius: 8px;
    background: var(--surface);
    color: var(--muted);
  }
  .t {
    flex: 0 1 auto;
    min-width: 0;
    overflow: hidden;
    white-space: nowrap;
    text-overflow: ellipsis;
  }
  .u {
    display: flex;
    align-items: center;
    gap: 4px;
    flex: 1;
    min-width: 0;
    overflow: hidden;
    white-space: nowrap;
    text-overflow: ellipsis;
    color: var(--muted);
    font-size: 12px;
  }
  .del {
    display: grid;
    place-items: center;
    width: 30px;
    height: 30px;
    flex: none;
    border-radius: 8px;
    color: var(--muted);
    opacity: 0;
    transition: opacity 0.12s, background 0.12s, color 0.12s;
  }
  .row:hover .del,
  .del:focus-visible {
    opacity: 1;
  }
  .del:hover {
    background: var(--hover);
    color: var(--text);
  }
  .empty {
    margin: 80px 0;
    text-align: center;
    color: var(--muted);
  }
  .err {
    display: flex;
    align-items: center;
    gap: 8px;
    margin-bottom: 12px;
    padding: 9px 14px;
    border-radius: 10px;
    background: color-mix(in srgb, #d6455d 14%, transparent);
    color: #d6455d;
  }
</style>
