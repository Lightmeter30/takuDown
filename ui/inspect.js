// Runs inside a page the user has opened. Never install a native bridge there.
(function () {
  const resources = [];
  function add(value, mime) {
    if (typeof value !== 'string' || !value.trim() || value.length > 32768 || resources.length >= 120) return;
    try {
      const url = new URL(value, document.baseURI);
      if (!/^https?:$/.test(url.protocol) || url.username || url.password) return;
      if (resources.some((x) => x.url === url.href)) return;
      resources.push({ url: url.href, mime: mime || '' });
    } catch (_) {}
  }
  document.querySelectorAll('video,audio,source,a[download]').forEach((el) => {
    if (el.tagName === 'SOURCE' && el.parentElement.tagName === 'PICTURE') return;
    const tag = el.tagName === 'SOURCE' ? el.parentElement.tagName : el.tagName;
    add(
      el.currentSrc || el.src || el.href,
      el.type || (tag === 'VIDEO' ? 'video/*' : tag === 'AUDIO' ? 'audio/*' : ''),
    );
  });
  document.querySelectorAll('meta[property],meta[name]').forEach((el) => {
    const key = el.getAttribute('property') || el.name;
    if (/^og:(video|audio)(:url|:secure_url)?$/i.test(key)) add(el.content, key.split(':')[1] + '/*');
    if (/^og:image(:url|:secure_url)?$/i.test(key)) add(el.content, 'image/*');
    if (key === 'twitter:player:stream') add(el.content, 'video/*');
  });
  function readSchema(obj, depth) {
    if (depth > 6 || !obj || typeof obj !== 'object') return;
    if (Array.isArray(obj)) {
      obj.slice(0, 60).forEach((x) => readSchema(x, depth + 1));
      return;
    }
    const tag = obj['@type'];
    if (tag === 'VideoObject' || tag === 'AudioObject' || tag === 'ImageObject')
      add(obj.contentUrl, tag.replace('Object', '').toLowerCase() + '/*');
    ['@graph', 'video', 'audio', 'mainEntity', 'image'].forEach((k) => readSchema(obj[k], depth + 1));
  }
  document.querySelectorAll('script[type="application/ld+json"]').forEach((el) => {
    if (el.textContent.length > 1500000) return;
    try {
      readSchema(JSON.parse(el.textContent), 0);
    } catch (_) {}
  });
  // A gallery can use extensionless CDN URLs that Android's request hook
  // cannot distinguish from scripts. Only consider loaded, full-size images.
  for (const img of Array.from(document.images).slice(0, 500)) {
    if (img.complete && img.naturalWidth >= 256 && img.naturalHeight >= 256) {
      add(img.currentSrc || img.src, 'image/*');
    }
  }
  // A site can expose a blob: player while the file is in a media request.
  performance
    .getEntriesByType('resource')
    .slice(-300)
    .forEach((entry) => {
      if (entry.initiatorType === 'video' || entry.initiatorType === 'audio')
        add(entry.name, entry.initiatorType + '/*');
      else if (/\.(m3u8|mpd|mp4|m4a|flv|webm)(\?|$)/i.test(entry.name)) add(entry.name, '');
    });
  return resources;
})();
