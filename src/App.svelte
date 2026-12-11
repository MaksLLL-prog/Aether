<script lang="ts">
  import { onMount } from 'svelte';
  import { listen } from '@tauri-apps/api/event';
  import { api, type BrowserState } from './lib/api';
  import {
    ArrowLeft,
    ArrowRight,
    RotateCw,
    Plus,
    X,
    ShieldCheck,
    Lock,
    EyeOff,
    Globe,
    Search,
    Loader,
    Star,
    BookMarked,
    History,
    Download,
  } from 'lucide-svelte';

  let browser = $state<BrowserState>({ tabs: [], active: null, bookmarked: false, downloading: 0 });
  let input = $state('');
  let editing = $state(false);
  let omnibox: HTMLInputElement | undefined = $state();

  const active = $derived(browser.tabs.find((t) => t.id === browser.active));
  const canBookmark = $derived(!!active && /^https?:\/\//.test(active.url));

  function pretty(url: string): string {
    return url.replace(/^https?:\/\//, '').replace(/\/$/, '');
  }

  // Смена вкладки или адреса сбрасывает режим ввода: фокус мог уйти в страницу,
  // а webview интерфейса об этом не узнаёт.
  function apply(next: BrowserState) {
    const prev = browser.tabs.find((t) => t.id === browser.active);
    const cur = next.tabs.find((t) => t.id === next.active);
    if (prev?.id !== cur?.id || prev?.url !== cur?.url) {
      editing = false;
      omnibox?.blur();
    }
    browser = next;
  }

  $effect(() => {
    if (!editing) input = active ? pretty(active.url) : '';
  });

  function submit() {
    const v = input.trim();
    if (!v) return;
    api.navigate(v);
    omnibox?.blur();
  }

  function onOmniKey(e: KeyboardEvent) {
    if (e.key === 'Escape') {
      editing = false;
      omnibox?.blur();
    }
  }

  onMount(() => {
    api.getState().then(apply);
    const offState = listen<BrowserState>('browser-state', (e) => apply(e.payload));
    const offFocus = listen('focus-omnibox', () => {
      omnibox?.focus();
      omnibox?.select();
    });
    return () => {
      offState.then((f) => f());
      offFocus.then((f) => f());
    };
  });
</script>

<div class="chrome">
  <div class="tabstrip" role="tablist">
    {#each browser.tabs as tab (tab.id)}
      <div
        class="tab"
        class:active={tab.id === browser.active}
        class:private={tab.private}
        role="tab"
        tabindex="0"
        aria-selected={tab.id === browser.active}
        onclick={() => api.switchTab(tab.id)}
        onkeydown={(e) => e.key === 'Enter' && api.switchTab(tab.id)}
        onauxclick={(e) => e.button === 1 && api.closeTab(tab.id)}
      >
        <span class="favicon">
          {#if tab.loading}
            <Loader size={14} class="spin" />
          {:else if tab.private}
            <EyeOff size={14} />
          {:else}
            <Globe size={14} />
          {/if}
        </span>
        <span class="title">{tab.title || 'Новая вкладка'}</span>
        <button
          class="close"
          aria-label="Закрыть вкладку"
          onclick={(e) => {
            e.stopPropagation();
            api.closeTab(tab.id);
          }}
        >
          <X size={14} />
        </button>
      </div>
    {/each}
    <button class="icon-btn" aria-label="Новая вкладка" title="Новая вкладка (Ctrl+T)" onclick={() => api.newTab()}>
      <Plus size={16} />
    </button>
    <button class="icon-btn" aria-label="Приватная вкладка" title="Приватная вкладка (Ctrl+Shift+N)" onclick={() => api.newTab(undefined, true)}>
      <EyeOff size={16} />
    </button>
  </div>

  <div class="toolbar">
    <button class="icon-btn" aria-label="Назад" title="Назад (Alt+←)" onclick={() => api.back()}>
      <ArrowLeft size={18} />
    </button>
    <button class="icon-btn" aria-label="Вперёд" title="Вперёд (Alt+→)" onclick={() => api.forward()}>
      <ArrowRight size={18} />
    </button>
    <button class="icon-btn" aria-label="Обновить" title="Обновить (Ctrl+R)" onclick={() => api.reload()}>
      <RotateCw size={17} />
    </button>

    <form
      class="omnibox"
      class:focus={editing}
      onsubmit={(e) => {
        e.preventDefault();
        submit();
      }}
    >
      <span class="lead">
        {#if editing || !active?.url}
          <Search size={15} />
        {:else if active.url.startsWith('https://')}
          <Lock size={15} />
        {:else}
          <Globe size={15} />
        {/if}
      </span>
      <input
        bind:this={omnibox}
        bind:value={input}
        onfocus={(e) => {
          editing = true;
          (e.currentTarget as HTMLInputElement).select();
        }}
        onblur={() => (editing = false)}
        onkeydown={onOmniKey}
        placeholder="Поиск или адрес"
        spellcheck="false"
        autocomplete="off"
        aria-label="Адресная строка"
      />
      <button
        type="button"
        class="star"
        class:on={browser.bookmarked}
        disabled={!canBookmark}
        aria-label={browser.bookmarked ? 'Убрать из закладок' : 'В закладки'}
        title={browser.bookmarked ? 'Убрать из закладок (Ctrl+D)' : 'В закладки (Ctrl+D)'}
        onclick={() => api.toggleBookmark()}
      >
        <Star size={16} />
      </button>
    </form>

    <button class="icon-btn" aria-label="Закладки" title="Закладки (Ctrl+Shift+B)" onclick={() => api.openPage('bookmarks')}>
      <BookMarked size={17} />
    </button>
    <button class="icon-btn" aria-label="История" title="История (Ctrl+H)" onclick={() => api.openPage('history')}>
      <History size={17} />
    </button>
    <button class="icon-btn dl" aria-label="Загрузки" title="Загрузки (Ctrl+J)" onclick={() => api.openPage('downloads')}>
      <Download size={17} />
      {#if browser.downloading > 0}
        <span class="badge">{browser.downloading}</span>
      {/if}
    </button>

    <div class="shield" title="Защита включена: трекеры блокируются, HTTPS принудительно, параметры слежения вырезаются">
      <ShieldCheck size={16} />
    </div>
  </div>
</div>
