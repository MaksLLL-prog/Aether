import { invoke } from '@tauri-apps/api/core';

export interface Tab {
  id: string;
  title: string;
  url: string;
  private: boolean;
  loading: boolean;
}

export interface BrowserState {
  tabs: Tab[];
  active: string | null;
  bookmarked: boolean;
  downloading: number;
}

export interface Bookmark {
  id: number;
  url: string;
  title: string;
  created: number;
}

export interface HistoryItem {
  url: string;
  title: string;
  visits: number;
  last_visit: number;
}

export interface DownloadItem {
  id: number;
  url: string;
  path: string;
  filename: string;
  state: 'progress' | 'done' | 'failed';
  size: number;
  started: number;
}

export const api = {
  // интерфейс браузера
  getState: () => invoke<BrowserState>('get_state'),
  newTab: (url?: string, priv = false) => invoke<string>('new_tab', { url, private: priv }),
  closeTab: (id: string) => invoke<void>('close_tab', { id }),
  switchTab: (id: string) => invoke<void>('switch_tab', { id }),
  navigate: (input: string) => invoke<void>('navigate', { input }),
  back: () => invoke<void>('go_back'),
  forward: () => invoke<void>('go_forward'),
  reload: () => invoke<void>('reload'),
  toggleBookmark: () => invoke<boolean>('toggle_bookmark'),
  openPage: (name: 'history' | 'bookmarks' | 'downloads') => invoke<void>('open_page', { name }),

  // внутренние страницы
  listBookmarks: (q = '') => invoke<Bookmark[]>('list_bookmarks', { q }),
  deleteBookmark: (id: number) => invoke<void>('delete_bookmark', { id }),
  listHistory: (q = '') => invoke<HistoryItem[]>('list_history', { q }),
  deleteHistory: (url: string) => invoke<void>('delete_history', { url }),
  clearHistory: () => invoke<void>('clear_history'),
  listDownloads: () => invoke<DownloadItem[]>('list_downloads'),
  openDownload: (id: number) => invoke<void>('open_download', { id }),
  revealDownload: (id: number) => invoke<void>('reveal_download', { id }),
  deleteDownload: (id: number) => invoke<void>('delete_download', { id }),
  clearDownloads: () => invoke<void>('clear_downloads'),
};
