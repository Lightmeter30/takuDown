async () => {
  if (location.origin !== 'https://www.xiaohongshu.com') return { error: 'tab' };
  const { id, path, quality } = JSON.parse(atob('__REQUEST__'));
  const post = /^\/(?:explore|discovery\/item|search_result)\/([a-f0-9]{24})\/?$/i;
  const matches = (pathname) => post.exec(pathname)?.[1] === id;
  const requested = new URL(path, location.origin);
  if (requested.origin !== location.origin || !matches(requested.pathname)) return { error: 'input' };
  // Extract only the requested note. The rest of the serialized state can contain
  // non-JSON expressions such as new Map(). Never execute page-provided code.
  function noteMap(text) {
    const field = '"noteDetailMap":';
    const key = text.indexOf(field);
    if (key < 0) return;
    const start = text.indexOf('{', key + field.length);
    if (start < 0) return;
    let depth = 0,
      string = false,
      escape = false;
    for (let i = start; i < text.length; i++) {
      const c = text[i];
      if (string) {
        if (escape) escape = false;
        else if (c === '\\') escape = true;
        else if (c === '"') string = false;
      } else if (c === '"') string = true;
      else if (c === '{') depth++;
      else if (c === '}' && --depth === 0) {
        return JSON.parse(text.slice(start, i + 1).replace(/:\s*undefined(?=\s*[,}])/g, ':null'));
      }
    }
  }
  function asset(raw) {
    try {
      const url = new URL(raw);
      if (
        !/^https?:$/.test(url.protocol) ||
        !url.hostname.endsWith('.xhscdn.com') ||
        url.port ||
        url.username ||
        url.password
      )
        return;
      url.protocol = 'https:';
      url.hash = '';
      return url.href;
    } catch {}
  }
  const urls = (list) => [...new Set(list.map(asset).filter(Boolean))].slice(0, 5);
  function collect(note) {
    if (note?.noteId !== id) return;
    const title = typeof note.title === 'string' ? note.title.trim().slice(0, 140) : '';
    if (note.type === 'video' || note.video?.media?.stream) {
      const max = { 720: 720, 1080: 1080 }[quality] || Infinity;
      const videos = Object.values(note.video?.media?.stream || {})
        .flat()
        .filter((v) => v && !v.drm && Math.min(v.height || 0, v.width || 0) <= max);
      videos.sort((a, b) => b.height * b.width - a.height * a.width || b.avgBitrate - a.avgBitrate);
      const candidates = urls(videos.flatMap((v) => [v.masterUrl, ...(v.backupUrls || [])]));
      if (candidates.length) return { title, video: true, items: [candidates] };
      return { error: 'video' };
    }
    const items = (note.imageList || []).map((img) =>
      urls([img.urlDefault, ...(img.infoList || []).map((v) => v.url), img.url, img.urlPre]),
    );
    if (items.length && items.every((v) => v.length)) return { title, video: false, items };
    return { error: 'empty' };
  }
  try {
    if (matches(location.pathname)) {
      const current = window.__INITIAL_STATE__?.note?.noteDetailMap?.[id]?.note;
      const result = collect(current);
      if (result && !result.error) return result;
      // A newly opened SPA post may only have its share parameters in the tab.
      if (!requested.search && location.search) requested.search = location.search;
    }
    const response = await fetch(requested, {
      credentials: 'same-origin',
      mode: 'same-origin',
      cache: 'no-store',
      signal: AbortSignal.timeout(22000),
    });
    const final = new URL(response.url);
    if (final.pathname.startsWith('/login')) return { error: 'login' };
    if (!response.ok || final.origin !== location.origin || !matches(final.pathname))
      return { error: 'expired' };
    const text = await response.text();
    const start = text.indexOf('window.__INITIAL_STATE__');
    if (start < 0) return { error: 'empty' };
    const map = noteMap(text.slice(start));
    const entry = map?.[id] || Object.values(map || {}).find((v) => v?.note?.noteId === id);
    return collect(entry?.note) || { error: 'empty' };
  } catch (error) {
    return { error: error instanceof SyntaxError ? 'empty' : 'network' };
  }
};
