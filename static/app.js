'use strict';
// Music Server web UI. Plain JS, no build step. Talks to the JSON API with the
// access token in localStorage; <audio>/<img> use a short-lived media token.
(() => {
  const $ = (sel) => document.querySelector(sel);
  const audio = $('#audio');
  const PAGE_SIZE = 60;

  const state = {
    token: localStorage.getItem('ms.token'),
    username: localStorage.getItem('ms.user') || '',
    mediaToken: null,
    mediaExp: 0,
    playlists: [],
    queue: [],
    index: -1,
    authMode: 'login',
    seeking: false,
  };

  // ---------------------------------------------------------------- helpers

  /** Create an element. Text is always set via text nodes (never innerHTML). */
  function h(tag, props, ...children) {
    const el = document.createElement(tag);
    if (props) {
      for (const [key, value] of Object.entries(props)) {
        if (value == null || value === false) continue;
        if (key === 'class') el.className = value;
        else if (key === 'text') el.textContent = value;
        else if (key === 'dataset') Object.assign(el.dataset, value);
        else if (key.startsWith('on')) el.addEventListener(key.slice(2), value);
        else el.setAttribute(key, value === true ? '' : value);
      }
    }
    for (const child of children.flat()) {
      if (child == null || child === false) continue;
      el.append(child instanceof Node ? child : String(child));
    }
    return el;
  }

  const fmtTime = (sec) => {
    if (!Number.isFinite(sec) || sec < 0) sec = 0;
    sec = Math.floor(sec);
    return `${Math.floor(sec / 60)}:${String(sec % 60).padStart(2, '0')}`;
  };
  const fmtLong = (sec) => {
    const hours = Math.floor(sec / 3600);
    const minutes = Math.floor((sec % 3600) / 60);
    return hours ? `${hours}時間${minutes}分` : `${minutes}分`;
  };

  let toastTimer;
  function toast(message, isError = false) {
    const el = $('#toast');
    el.textContent = message;
    el.className = isError ? 'toast toast-error' : 'toast';
    el.hidden = false;
    clearTimeout(toastTimer);
    toastTimer = setTimeout(() => { el.hidden = true; }, 4000);
  }

  // ---------------------------------------------------------------- API

  class ApiError extends Error {
    constructor(status, message) {
      super(message);
      this.status = status;
    }
  }

  async function api(method, path, body) {
    const headers = {};
    if (state.token) headers.Authorization = `Bearer ${state.token}`;
    if (body !== undefined) headers['Content-Type'] = 'application/json';
    const res = await fetch(`/api${path}`, {
      method,
      headers,
      body: body !== undefined ? JSON.stringify(body) : undefined,
    });
    if (res.status === 401 && state.token && !path.startsWith('/auth/')) {
      logout('セッションの有効期限が切れました。もう一度ログインしてください。');
      throw new ApiError(401, 'unauthorized');
    }
    if (!res.ok) {
      let message = res.statusText;
      try { message = (await res.json()).message || message; } catch { /* not JSON */ }
      throw new ApiError(res.status, message);
    }
    return res.status === 204 ? null : res.json();
  }
  const get = (path) => api('GET', path);

  function fail(err) {
    if (err instanceof ApiError && err.status === 401) return; // already sent to login
    console.error(err);
    toast(err.message || String(err), true);
  }

  // Media token: read-only, used as ?token= on stream / cover URLs.
  async function refreshMediaToken() {
    const res = await api('POST', '/media-token');
    state.mediaToken = res.token;
    state.mediaExp = res.expires_at;
  }
  function ensureMediaToken() {
    if (!state.mediaToken || state.mediaExp - Date.now() / 1000 < 2 * 3600) {
      return refreshMediaToken();
    }
    return Promise.resolve();
  }
  setInterval(() => { if (state.token) ensureMediaToken().catch(() => {}); }, 10 * 60 * 1000);

  const mediaUrl = (path) => `/api${path}?token=${encodeURIComponent(state.mediaToken || '')}`;
  const coverUrl = (albumId) => mediaUrl(`/albums/${albumId}/cover`);

  // ---------------------------------------------------------------- auth

  function showAuth(message) {
    $('#app-view').hidden = true;
    $('#auth-view').hidden = false;
    $('#auth-error').textContent = message || '';
    $('#auth-username').focus();
  }

  function setAuthMode(mode) {
    state.authMode = mode;
    document.querySelectorAll('.auth-tab').forEach((b) => {
      b.classList.toggle('active', b.dataset.mode === mode);
    });
    $('#auth-submit').textContent = mode === 'login' ? 'ログイン' : '登録してはじめる';
    $('#auth-hint').hidden = mode === 'login';
    $('#auth-password').autocomplete = mode === 'login' ? 'current-password' : 'new-password';
    $('#auth-error').textContent = '';
  }

  async function submitAuth(event) {
    event.preventDefault();
    const username = $('#auth-username').value.trim();
    const password = $('#auth-password').value;
    const button = $('#auth-submit');
    button.disabled = true;
    $('#auth-error').textContent = '';
    try {
      const res = await api('POST', `/auth/${state.authMode}`, { username, password });
      state.token = res.token;
      state.username = res.user.username;
      localStorage.setItem('ms.token', state.token);
      localStorage.setItem('ms.user', state.username);
      $('#auth-password').value = '';
      await startApp();
    } catch (err) {
      $('#auth-error').textContent = err.message;
    } finally {
      button.disabled = false;
    }
  }

  function logout(message) {
    audio.pause();
    audio.removeAttribute('src');
    audio.load();
    state.token = null;
    state.mediaToken = null;
    state.queue = [];
    state.index = -1;
    localStorage.removeItem('ms.token');
    localStorage.removeItem('ms.user');
    updateNowPlaying();
    showAuth(message);
  }

  async function startApp() {
    try {
      const me = await get('/me');
      state.username = me.username;
      await refreshMediaToken();
    } catch (err) {
      if (!(err instanceof ApiError && err.status === 401)) {
        showAuth(`サーバーに接続できません: ${err.message}`);
      }
      return;
    }
    $('#auth-view').hidden = true;
    $('#app-view').hidden = false;
    $('#user-name').textContent = state.username;
    await loadPlaylists().catch(fail);
    if (!location.hash || location.hash === '#') location.hash = '#/albums';
    else route();
  }

  // ---------------------------------------------------------------- routing

  const routes = [
    [/^#\/albums$/, viewAlbums],
    [/^#\/artists$/, viewArtists],
    [/^#\/artist\/([\w-]+)$/, viewArtist],
    [/^#\/album\/([\w-]+)$/, viewAlbum],
    [/^#\/tracks$/, viewTracks],
    [/^#\/search\?q=(.*)$/, (q) => viewSearch(decodeURIComponent(q))],
    [/^#\/playlist\/([\w-]+)$/, viewPlaylist],
    [/^#\/queue$/, viewQueue],
  ];
  let routeSeq = 0;

  async function route() {
    if (!state.token) return;
    const hash = location.hash || '#/albums';
    const content = $('#content');
    for (const [pattern, view] of routes) {
      const match = hash.match(pattern);
      if (!match) continue;
      const seq = ++routeSeq;
      highlightNav(hash);
      content.replaceChildren(h('div', { class: 'loading', text: '読み込み中…' }));
      try {
        const node = await view(...match.slice(1));
        if (seq !== routeSeq) return; // a newer navigation won
        content.replaceChildren(node);
        content.scrollTop = 0;
        markPlaying();
      } catch (err) {
        if (seq !== routeSeq) return;
        if (err instanceof ApiError && err.status === 401) return;
        content.replaceChildren(h('div', { class: 'empty' },
          h('h2', { text: '表示できませんでした' }), h('p', { text: err.message })));
      }
      return;
    }
    location.hash = '#/albums';
  }

  function highlightNav(hash) {
    const section = hash.split('/')[1] || '';
    document.querySelectorAll('[data-nav]').forEach((a) => {
      const active = a.dataset.nav === section
        || (section === 'album' && a.dataset.nav === 'albums')
        || (section === 'artist' && a.dataset.nav === 'artists');
      a.classList.toggle('active', active);
    });
    document.querySelectorAll('#playlist-nav a').forEach((a) => {
      a.classList.toggle('active', a.getAttribute('href') === hash);
    });
  }

  // ---------------------------------------------------------------- views

  /** Fetch `path` page by page; `render(items)` appends; returns the button. */
  async function paged(path, render) {
    let page = 1;
    const more = h('button', { class: 'btn load-more', text: 'さらに読み込む' });
    async function load() {
      more.disabled = true;
      const sep = path.includes('?') ? '&' : '?';
      const items = await get(`${path}${sep}page=${page}&limit=${PAGE_SIZE}`);
      render(items);
      page += 1;
      more.hidden = items.length < PAGE_SIZE;
      more.disabled = false;
      return items;
    }
    more.addEventListener('click', () => load().catch(fail));
    const first = await load();
    return { first, more };
  }

  function emptyLibrary() {
    return h('div', { class: 'empty' },
      h('h2', { text: 'ライブラリは空です' }),
      h('p', { text: 'サイドバーの「ライブラリをスキャン」で音楽フォルダを取り込んでください。' }));
  }

  function albumCard(album) {
    return h('a', { class: 'card', href: `#/album/${album.id}` },
      h('img', { class: 'cover', src: coverUrl(album.id), alt: '', loading: 'lazy' }),
      h('div', { class: 'card-title', text: album.title, title: album.title }),
      h('div', { class: 'card-sub', text: album.artist_name + (album.year ? ` · ${album.year}` : '') }));
  }

  async function viewAlbums() {
    const grid = h('div', { class: 'grid' });
    const { first, more } = await paged('/albums', (items) => grid.append(...items.map(albumCard)));
    if (!first.length) return emptyLibrary();
    return h('section', null, h('h1', { text: 'アルバム' }), grid, more);
  }

  async function viewArtists() {
    const list = h('div', { class: 'artist-list' });
    const { first, more } = await paged('/artists', (items) => list.append(...items.map((a) =>
      h('a', { class: 'artist-row', href: `#/artist/${a.id}` },
        h('span', { class: 'artist-name', text: a.name }),
        h('span', { class: 'muted', text: `${a.album_count} 枚` })))));
    if (!first.length) return emptyLibrary();
    return h('section', null, h('h1', { text: 'アーティスト' }), list, more);
  }

  async function viewArtist(id) {
    const [artist, albums] = await Promise.all([get(`/artists/${id}`), get(`/artists/${id}/albums`)]);
    const playAll = async (shuffle) => {
      const lists = await Promise.all(albums.map((a) => get(`/albums/${a.id}/tracks`)));
      const tracks = lists.flat();
      if (tracks.length) playList(shuffle ? shuffled(tracks) : tracks, 0);
    };
    return h('section', null,
      h('div', { class: 'page-header' },
        h('div', null,
          h('div', { class: 'eyebrow', text: 'アーティスト' }),
          h('h1', { text: artist.name }),
          h('div', { class: 'muted', text: `${artist.album_count} 枚のアルバム` }),
          h('div', { class: 'header-actions' },
            h('button', { class: 'btn btn-primary', onclick: () => playAll(false).catch(fail) }, '▶ すべて再生'),
            h('button', { class: 'btn', onclick: () => playAll(true).catch(fail) }, 'シャッフル')))),
      h('div', { class: 'grid' }, albums.map(albumCard)));
  }

  async function viewAlbum(id) {
    const [album, tracks] = await Promise.all([get(`/albums/${id}`), get(`/albums/${id}/tracks`)]);
    const total = tracks.reduce((sum, t) => sum + (t.duration || 0), 0);
    const { table } = trackTable(tracks, { album: false, numbers: 'track' });
    return h('section', null,
      h('div', { class: 'page-header' },
        h('img', { class: 'cover cover-large', src: coverUrl(album.id), alt: '' }),
        h('div', null,
          h('div', { class: 'eyebrow', text: 'アルバム' }),
          h('h1', { text: album.title }),
          h('div', { class: 'muted' },
            h('a', { href: `#/artist/${album.artist_id}`, text: album.artist_name }),
            album.year ? ` · ${album.year}` : '',
            ` · ${tracks.length} 曲 · ${fmtLong(total)}`),
          h('div', { class: 'header-actions' },
            h('button', { class: 'btn btn-primary', onclick: () => tracks.length && playList(tracks, 0) }, '▶ 再生'),
            h('button', { class: 'btn', onclick: () => tracks.length && playList(shuffled(tracks), 0) }, 'シャッフル'),
            h('button', { class: 'btn', onclick: () => enqueue(tracks) }, 'キューに追加'),
            h('button', { class: 'btn', onclick: () => openPicker(tracks) }, 'プレイリストに追加')))),
      table);
  }

  async function viewTracks() {
    const tt = trackTable([]);
    const { first, more } = await paged('/tracks', (items) => tt.append(items));
    if (!first.length) return emptyLibrary();
    return h('section', null, h('h1', { text: 'すべての曲' }), tt.table, more);
  }

  async function viewSearch(q) {
    $('#search-input').value = q;
    const res = await get(`/search?q=${encodeURIComponent(q)}`);
    const sections = [h('h1', null, '検索: ', h('span', { class: 'accent', text: q }))];
    if (res.artists.length) {
      sections.push(h('h2', { text: 'アーティスト' }), h('div', { class: 'artist-list' },
        res.artists.map((a) => h('a', { class: 'artist-row', href: `#/artist/${a.id}` },
          h('span', { class: 'artist-name', text: a.name }),
          h('span', { class: 'muted', text: `${a.album_count} 枚` })))));
    }
    if (res.albums.length) {
      sections.push(h('h2', { text: 'アルバム' }), h('div', { class: 'grid' }, res.albums.map(albumCard)));
    }
    if (res.tracks.length) {
      sections.push(h('h2', { text: '曲' }), trackTable(res.tracks).table);
    }
    if (!res.artists.length && !res.albums.length && !res.tracks.length) {
      sections.push(h('div', { class: 'empty' }, h('p', { text: '一致するものは見つかりませんでした。' })));
    }
    return h('section', null, sections);
  }

  async function viewPlaylist(id) {
    const pl = await get(`/playlists/${id}`);
    const tracks = pl.tracks;
    const ids = tracks.map((t) => t.id);

    const reorder = async (from, to) => {
      const order = ids.slice();
      const [moved] = order.splice(from, 1);
      order.splice(to, 0, moved);
      await api('PUT', `/playlists/${id}/tracks`, { track_ids: order });
      route();
    };
    const remove = async (trackId) => {
      await api('DELETE', `/playlists/${id}/tracks/${trackId}`);
      await loadPlaylists();
      route();
    };
    const rename = async () => {
      const name = prompt('プレイリスト名', pl.name);
      if (name == null || !name.trim()) return;
      await api('PATCH', `/playlists/${id}`, { name });
      await loadPlaylists();
      route();
    };
    const destroy = async () => {
      if (!confirm(`プレイリスト「${pl.name}」を削除しますか？`)) return;
      await api('DELETE', `/playlists/${id}`);
      await loadPlaylists();
      location.hash = '#/albums';
    };

    const { table } = trackTable(tracks, {
      extraActions: (t, i) => [
        h('button', { class: 'icon-btn', title: '上へ', 'aria-label': '上へ', disabled: i === 0,
          onclick: () => reorder(i, i - 1).catch(fail) }, '↑'),
        h('button', { class: 'icon-btn', title: '下へ', 'aria-label': '下へ', disabled: i === tracks.length - 1,
          onclick: () => reorder(i, i + 1).catch(fail) }, '↓'),
        h('button', { class: 'icon-btn danger', title: 'プレイリストから削除', 'aria-label': 'プレイリストから削除',
          onclick: () => remove(t.id).catch(fail) }, '✕'),
      ],
      noPlaylistAction: true,
    });

    return h('section', null,
      h('div', { class: 'page-header' },
        h('div', null,
          h('div', { class: 'eyebrow', text: 'プレイリスト' }),
          h('h1', { text: pl.name }),
          h('div', { class: 'muted', text: `${pl.track_count} 曲 · ${fmtLong(pl.total_duration)}` }),
          h('div', { class: 'header-actions' },
            h('button', { class: 'btn btn-primary', disabled: !tracks.length, onclick: () => playList(tracks, 0) }, '▶ 再生'),
            h('button', { class: 'btn', disabled: !tracks.length, onclick: () => playList(shuffled(tracks), 0) }, 'シャッフル'),
            h('button', { class: 'btn', onclick: () => rename().catch(fail) }, '名前を変更'),
            h('button', { class: 'btn btn-danger', onclick: () => destroy().catch(fail) }, '削除')))),
      tracks.length ? table : h('div', { class: 'empty' },
        h('p', { text: 'まだ曲がありません。曲の「♫」ボタンからこのプレイリストに追加できます。' })));
  }

  async function viewQueue() {
    if (!state.queue.length) {
      return h('section', null, h('h1', { text: '再生キュー' }),
        h('div', { class: 'empty' }, h('p', { text: 'キューは空です。' })));
    }
    const { table } = trackTable(state.queue, {
      queue: true,
      extraActions: (t, i) => [
        h('button', { class: 'icon-btn danger', title: 'キューから外す', 'aria-label': 'キューから外す',
          onclick: () => { removeFromQueue(i); route(); } }, '✕'),
      ],
    });
    return h('section', null,
      h('div', { class: 'page-header' },
        h('div', null,
          h('h1', { text: '再生キュー' }),
          h('div', { class: 'muted', text: `${state.queue.length} 曲` }),
          h('div', { class: 'header-actions' },
            h('button', { class: 'btn', onclick: () => { clearQueue(); route(); } }, 'キューをクリア')))),
      table);
  }

  /** Track list table. Playing a row plays the whole (currently loaded) list from it. */
  function trackTable(initial, opts = {}) {
    const list = [];
    const tbody = h('tbody');
    const showAlbum = opts.album !== false;
    const table = h('table', { class: 'tracks' },
      h('thead', null, h('tr', null,
        h('th', { class: 'col-num', text: '#' }),
        h('th', { text: 'タイトル' }),
        showAlbum && h('th', { class: 'col-album', text: 'アルバム' }),
        h('th', { class: 'col-time', text: '時間' }),
        h('th', { class: 'col-actions' }))),
      tbody);

    const play = (i) => (opts.queue ? playQueueIndex(i) : playList(list, i));

    function row(t, i) {
      const number = opts.numbers === 'track' ? (t.track_number ?? '') : i + 1;
      const actions = [
        !opts.queue && h('button', { class: 'icon-btn', title: 'キューに追加', 'aria-label': 'キューに追加',
          onclick: () => enqueue([t]) }, '＋'),
        !opts.noPlaylistAction && h('button', { class: 'icon-btn', title: 'プレイリストに追加',
          'aria-label': 'プレイリストに追加', onclick: () => openPicker([t]) }, '♫'),
        ...(opts.extraActions ? opts.extraActions(t, i) : []),
      ];
      return h('tr', { dataset: { trackId: t.id, index: i }, ondblclick: () => play(i) },
        h('td', { class: 'col-num' },
          h('span', { class: 'num', text: number }),
          h('button', { class: 'icon-btn row-play', title: '再生', 'aria-label': '再生', onclick: () => play(i) }, '▶')),
        h('td', { class: 'col-title' },
          h('div', { class: 't-title', text: t.title }),
          h('div', { class: 't-sub' }, h('a', { href: `#/artist/${t.artist_id}`, text: t.artist_name }))),
        showAlbum && h('td', { class: 'col-album' }, h('a', { href: `#/album/${t.album_id}`, text: t.album_title })),
        h('td', { class: 'col-time', text: t.duration != null ? fmtTime(t.duration) : '' }),
        h('td', { class: 'col-actions' }, actions));
    }

    function append(more) {
      const start = list.length;
      list.push(...more);
      tbody.append(...more.map((t, k) => row(t, start + k)));
    }
    append(initial);
    return { table, append };
  }

  function shuffled(items) {
    const copy = items.slice();
    for (let i = copy.length - 1; i > 0; i -= 1) {
      const j = Math.floor(Math.random() * (i + 1));
      [copy[i], copy[j]] = [copy[j], copy[i]];
    }
    return copy;
  }

  // ---------------------------------------------------------------- playlists

  async function loadPlaylists() {
    state.playlists = await get('/playlists');
    $('#playlist-nav').replaceChildren(...state.playlists.map((p) =>
      h('a', { href: `#/playlist/${p.id}` },
        h('span', { class: 'pl-name', text: p.name }),
        h('span', { class: 'pl-count', text: p.track_count }))));
    highlightNav(location.hash);
  }

  async function createPlaylist() {
    const name = prompt('新しいプレイリストの名前');
    if (name == null || !name.trim()) return null;
    const pl = await api('POST', '/playlists', { name });
    await loadPlaylists();
    return pl;
  }

  let pickerTracks = [];
  async function openPicker(tracks) {
    pickerTracks = tracks;
    // Refresh first: playlists may have changed in another tab.
    await loadPlaylists().catch(fail);
    const list = $('#picker-list');
    list.replaceChildren(...(state.playlists.length
      ? state.playlists.map((p) => h('button', {
        type: 'button', class: 'picker-item',
        onclick: () => addToPlaylist(p.id, p.name).catch(fail),
      }, h('span', { text: p.name }), h('span', { class: 'muted', text: `${p.track_count} 曲` })))
      : [h('p', { class: 'muted', text: 'プレイリストがまだありません。' })]));
    $('#picker').showModal();
  }

  async function addToPlaylist(playlistId, name) {
    $('#picker').close();
    let added = 0;
    let skipped = 0;
    for (const t of pickerTracks) {
      try {
        await api('POST', `/playlists/${playlistId}/tracks`, { track_id: t.id });
        added += 1;
      } catch (err) {
        if (err instanceof ApiError && err.status === 400) skipped += 1;
        else throw err;
      }
    }
    toast(`「${name}」に ${added} 曲追加しました${skipped ? `（${skipped} 曲は追加済み）` : ''}`);
    await loadPlaylists();
    if (location.hash === `#/playlist/${playlistId}`) route();
  }

  // ---------------------------------------------------------------- player

  const current = () => state.queue[state.index];

  function playList(tracks, index) {
    state.queue = tracks.slice();
    state.index = index;
    playCurrent();
  }

  function playQueueIndex(index) {
    state.index = index;
    playCurrent();
  }

  function enqueue(tracks) {
    if (!tracks.length) return;
    const wasEmpty = state.queue.length === 0;
    state.queue.push(...tracks);
    toast(`${tracks.length} 曲をキューに追加しました`);
    if (wasEmpty) playQueueIndex(0);
  }

  function removeFromQueue(i) {
    state.queue.splice(i, 1);
    if (i < state.index) {
      state.index -= 1;
    } else if (i === state.index) {
      if (state.queue.length === 0) { clearQueue(); return; }
      state.index = Math.min(state.index, state.queue.length - 1);
      playCurrent();
    }
  }

  function clearQueue() {
    audio.pause();
    audio.removeAttribute('src');
    audio.load();
    state.queue = [];
    state.index = -1;
    updateNowPlaying();
  }

  async function playCurrent() {
    const track = current();
    if (!track) return;
    try {
      await ensureMediaToken();
    } catch (err) {
      fail(err);
      return;
    }
    audio.src = mediaUrl(`/stream/${track.id}`);
    audio.play().catch((err) => {
      if (err.name !== 'AbortError') toast(`再生できません: ${err.message}`, true);
    });
    updateNowPlaying();
  }

  function next() {
    if (state.index < state.queue.length - 1) {
      state.index += 1;
      playCurrent();
    } else {
      audio.pause();
    }
  }

  function prev() {
    if (audio.currentTime > 3 || state.index <= 0) {
      audio.currentTime = 0;
      return;
    }
    state.index -= 1;
    playCurrent();
  }

  function togglePlay() {
    if (!audio.getAttribute('src')) {
      if (state.queue.length) playQueueIndex(Math.max(state.index, 0));
      return;
    }
    if (audio.paused) audio.play().catch(fail);
    else audio.pause();
  }

  function updateNowPlaying() {
    const track = current();
    const cover = $('#np-cover');
    if (track) {
      $('#np-title').textContent = track.title;
      $('#np-artist').textContent = `${track.artist_name} — ${track.album_title}`;
      cover.src = coverUrl(track.album_id);
      cover.hidden = false;
      document.title = `${track.title} - ${track.artist_name}`;
    } else {
      $('#np-title').textContent = '再生していません';
      $('#np-artist').textContent = '';
      cover.removeAttribute('src');
      cover.hidden = true;
      document.title = 'Music Server';
      $('#seek').max = 0;
      $('#seek').value = 0;
      $('#time-current').textContent = '0:00';
      $('#time-total').textContent = '0:00';
    }
    markPlaying();
    updateMediaSession(track);
  }

  function markPlaying() {
    const track = current();
    document.querySelectorAll('tr[data-track-id]').forEach((tr) => {
      tr.classList.toggle('playing', !!track && tr.dataset.trackId === track.id);
    });
  }

  function updateMediaSession(track) {
    if (!('mediaSession' in navigator)) return;
    navigator.mediaSession.metadata = track ? new MediaMetadata({
      title: track.title,
      artist: track.artist_name,
      album: track.album_title,
      artwork: [{ src: new URL(coverUrl(track.album_id), location.href).href }],
    }) : null;
  }

  function bindPlayer() {
    const seek = $('#seek');
    const play = $('#btn-play');

    $('#btn-prev').addEventListener('click', prev);
    $('#btn-next').addEventListener('click', next);
    play.addEventListener('click', togglePlay);

    audio.addEventListener('play', () => { play.textContent = '⏸'; play.title = '一時停止'; });
    audio.addEventListener('pause', () => { play.textContent = '▶'; play.title = '再生'; });
    audio.addEventListener('ended', next);
    audio.addEventListener('error', () => {
      if (audio.getAttribute('src')) toast('この曲を再生できませんでした', true);
    });
    audio.addEventListener('durationchange', () => {
      seek.max = Number.isFinite(audio.duration) ? Math.floor(audio.duration) : 0;
      $('#time-total').textContent = fmtTime(audio.duration);
    });
    audio.addEventListener('timeupdate', () => {
      if (state.seeking) return;
      seek.value = Math.floor(audio.currentTime);
      $('#time-current').textContent = fmtTime(audio.currentTime);
    });
    seek.addEventListener('input', () => {
      state.seeking = true;
      $('#time-current').textContent = fmtTime(Number(seek.value));
    });
    seek.addEventListener('change', () => {
      audio.currentTime = Number(seek.value);
      state.seeking = false;
    });

    const volume = $('#volume');
    const saved = Number(localStorage.getItem('ms.volume'));
    if (localStorage.getItem('ms.volume') !== null && saved >= 0 && saved <= 1) volume.value = saved;
    audio.volume = Number(volume.value);
    volume.addEventListener('input', () => {
      audio.volume = Number(volume.value);
      localStorage.setItem('ms.volume', volume.value);
    });

    if ('mediaSession' in navigator) {
      navigator.mediaSession.setActionHandler('play', togglePlay);
      navigator.mediaSession.setActionHandler('pause', togglePlay);
      navigator.mediaSession.setActionHandler('previoustrack', prev);
      navigator.mediaSession.setActionHandler('nexttrack', next);
    }

    document.addEventListener('keydown', (e) => {
      const tag = (e.target.tagName || '').toLowerCase();
      if (e.code === 'Space' && !['input', 'textarea', 'button', 'select', 'a'].includes(tag)
          && !$('#app-view').hidden) {
        e.preventDefault();
        togglePlay();
      }
    });
  }

  // ---------------------------------------------------------------- library scan

  async function scanLibrary() {
    const button = $('#scan-btn');
    button.disabled = true;
    button.textContent = 'スキャン中…';
    try {
      const r = await api('POST', '/library/scan');
      toast(`スキャン完了: 追加 ${r.tracks_added} 曲 / 削除 ${r.tracks_removed} 曲`
        + (r.errors ? ` / 読み込めなかったファイル ${r.errors} 件` : ''));
      route();
    } catch (err) {
      fail(err);
    } finally {
      button.disabled = false;
      button.textContent = 'ライブラリをスキャン';
    }
  }

  // ---------------------------------------------------------------- init

  function init() {
    document.querySelectorAll('.auth-tab').forEach((b) => {
      b.addEventListener('click', () => setAuthMode(b.dataset.mode));
    });
    $('#auth-form').addEventListener('submit', submitAuth);
    $('#logout-btn').addEventListener('click', () => logout());
    $('#scan-btn').addEventListener('click', scanLibrary);
    $('#new-playlist').addEventListener('click', async () => {
      try {
        const pl = await createPlaylist();
        if (pl) location.hash = `#/playlist/${pl.id}`;
      } catch (err) { fail(err); }
    });
    $('#picker-new').addEventListener('click', async () => {
      try {
        const pl = await createPlaylist();
        if (pl) await addToPlaylist(pl.id, pl.name);
      } catch (err) { fail(err); }
    });
    $('#search-form').addEventListener('submit', (e) => {
      e.preventDefault();
      const q = $('#search-input').value.trim();
      if (q) location.hash = `#/search?q=${encodeURIComponent(q)}`;
    });
    window.addEventListener('hashchange', route);
    bindPlayer();

    if (state.token) startApp();
    else showAuth();
  }

  init();
})();
