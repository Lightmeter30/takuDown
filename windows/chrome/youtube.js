// Injected only on the disposable watch tab created for this one requested ID.
// Observe the original, unencrypted MSE buffers. Never inspect network headers,
// account storage, player signatures or the user's existing playback tabs.
(() => {
  const id = '__VIDEO_ID__';
  const key = '__JOB_KEY__';
  const owned = () =>
    window === window.top &&
    location.origin === 'https://www.youtube.com' &&
    location.pathname === '/watch' &&
    new URL(location.href).searchParams.get('v') === id;
  if (!owned() || !window.MediaSource || !window.SourceBuffer || window[key]) return;
  const urls = new WeakMap();
  const buffers = new WeakMap();
  const tracks = [];
  const limit = 64 * 1024 * 1024;
  let queued = 0,
    error = '',
    selected,
    started = false,
    last = Date.now();
  const create = URL.createObjectURL;
  const add = MediaSource.prototype.addSourceBuffer;
  const append = SourceBuffer.prototype.appendBuffer;
  const player = () => document.querySelector('#movie_player');
  const video = () => player()?.querySelector('video.html5-main-video, video');
  const advertising = () =>
    player()?.classList.contains('ad-showing') || player()?.classList.contains('ad-interrupting');
  function stop(reason) {
    error = reason;
    for (const track of tracks) track.data = [];
    queued = 0;
    URL.createObjectURL = create;
    MediaSource.prototype.addSourceBuffer = add;
    SourceBuffer.prototype.appendBuffer = append;
    clearInterval(watchdog);
    if (owned()) video()?.pause();
  }
  const watchdog = setInterval(() => {
    if (!owned() || Date.now() - last > 45000) stop('tab');
  }, 4000);
  document.addEventListener('encrypted', () => stop('drm'), { once: true, capture: true });
  document.addEventListener(
    'loadedmetadata',
    (e) => {
      if (!error && owned() && e.target instanceof HTMLVideoElement) e.target.muted = true;
    },
    true,
  );
  URL.createObjectURL = function (object) {
    const url = create.apply(this, arguments);
    if (object instanceof MediaSource) urls.set(object, url);
    return url;
  };
  MediaSource.prototype.addSourceBuffer = function (mime) {
    const b = add.apply(this, arguments);
    const kind = /^(video|audio)\/(?:mp4|webm)\b/i.exec(mime)?.[1];
    if (kind && tracks.length < 16) {
      const track = { kind, source: this, buffer: b, data: [], first: Infinity, sent: 0 };
      tracks.push(track);
      buffers.set(b, track);
    }
    return b;
  };
  SourceBuffer.prototype.appendBuffer = function (input) {
    const track = buffers.get(this);
    const result = append.apply(this, arguments);
    if (track && !error && input.byteLength) {
      if (queued + input.byteLength > limit) stop('backlog');
      else if (owned() && !video()?.mediaKeys && !advertising()) {
        const bytes = new Uint8Array(input.buffer || input, input.byteOffset || 0, input.byteLength);
        track.data.push(bytes.slice());
        queued += bytes.byteLength;
      }
    }
    return result;
  };
  function extract(track, budget) {
    if (!track || !track.data.length) return '';
    let n = 0;
    const parts = [];
    while (track.data.length && n < budget) {
      const bytes = track.data[0];
      const count = Math.min(budget - n, bytes.length);
      parts.push(bytes.subarray(0, count));
      n += count;
      if (count < bytes.length) track.data[0] = bytes.subarray(count);
      else track.data.shift();
    }
    queued -= n;
    track.sent += n;
    const bytes = new Uint8Array(n);
    let offset = 0;
    for (const p of parts) {
      bytes.set(p, offset);
      offset += p.length;
    }
    if (bytes.toBase64) return bytes.toBase64();
    const blocks = [];
    for (let i = 0; i < n; i += 16384) blocks.push(String.fromCharCode(...bytes.subarray(i, i + 16384)));
    return btoa(blocks.join(''));
  }
  function end(track) {
    if (!track || track.buffer.updating) return 0;
    const ranges = track.buffer.buffered;
    if (!ranges.length) return 0;
    const start = ranges.start(0);
    track.first = Math.min(track.first, start);
    if (ranges.length !== 1 || track.first > 0.5) return 0;
    return ranges.end(0);
  }
  window[key] = (operation) => {
    if (!owned()) return { error: 'tab' };
    last = Date.now();
    if (operation === 'close') {
      stop('closed');
      delete window[key];
      setTimeout(() => {
        if (owned()) window.close();
      }, 35);
      return { closed: true };
    }
    if (error) return { error };
    const p = player(),
      v = video();
    if (v?.mediaKeys) {
      stop('drm');
      return { error };
    }
    if (advertising()) return { wait: 'ad' };
    const result = p?.getPlayerResponse?.();
    if (result?.playabilityStatus && result.playabilityStatus.status !== 'OK')
      return { error: result.playabilityStatus.status === 'LOGIN_REQUIRED' ? 'login' : 'unavailable' };
    const info = result?.videoDetails;
    if (info?.isLiveContent && (info.isLive || v?.duration === Infinity)) return { error: 'live' };
    if (!v || !p || !info || info.videoId !== id || !v.currentSrc) return { wait: 'player' };
    if (result.streamingData?.licenseInfos?.length) {
      stop('drm');
      return { error };
    }
    const active = tracks.filter((track) => urls.get(track.source) === v.currentSrc);
    const visual = active.find((t) => t.kind === 'video');
    const audio = active.find((t) => t.kind === 'audio');
    if (!visual || !Number.isFinite(v.duration) || !v.duration) return { wait: 'buffers' };
    if (selected && selected !== visual) return { error: 'changed' };
    selected = visual;
    if (!started) {
      started = true;
      v.muted = true;
      if (v.paused && !v.ended) v.play().catch(() => {});
    }
    let through;
    try {
      through = Math.min(end(visual), audio ? end(audio) : Infinity);
    } catch {
      return { error: 'changed' };
    }
    const full = through >= v.duration - Math.min(0.25, v.duration * 0.02);
    if (full && !v.paused) v.pause();
    const videoData = extract(visual, 2 * 1024 * 1024);
    const audioData = extract(audio, 384 * 1024);
    return {
      title: String(info.title || '').slice(0, 160),
      duration: v.duration,
      through,
      playing: !v.paused || full,
      hasAudio: !!audio,
      video: videoData,
      audio: audioData,
      done: full && !visual.data.length && !audio?.data.length,
    };
  };
})();
