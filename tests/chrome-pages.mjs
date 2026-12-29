// Deterministic page fixtures. Run with the bundled Node.js, without a browser,
// network access, profile or cookies.
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { runInNewContext } from 'node:vm';

const read = (file) => readFileSync(new URL('../windows/chrome/' + file, import.meta.url), 'utf8');
const root = 'https://www.xiaohongshu.com';
const id = '0123456789abcdef01234567';
const path = '/explore/' + id;
const image = 'https://test.xhscdn.com/asset.jpg';
const src = 'https://video.xhscdn.com/item.mp4';
const normal = {
  noteId: id,
  type: 'normal',
  title: 'test',
  imageList: [
    { urlDefault: image, infoList: [{ url: image }] },
    { urlPre: 'http://test.xhscdn.com/second.png' },
  ],
};
async function resolve(note, quality = 'best', options = {}) {
  const request = btoa(JSON.stringify({ id, path, quality }));
  const state = JSON.stringify({ [id]: { note } }).replace('"test"', '"test } { \\"quoted\\""');
  const payload = 'window.__INITIAL_STATE__={"note":{"noteDetailMap":' + state + '},"other":new Map([])};';
  const context = {
    location: new URL(options.origin || root),
    URL,
    window: {},
    AbortSignal,
    atob,
    fetch: async (url, init) => {
      assert.equal(url.href, root + path);
      assert.equal(init.credentials, 'same-origin');
      assert.equal(init.mode, 'same-origin');
      return { ok: true, url: options.redirect || url.href, text: async () => payload };
    },
  };
  return await runInNewContext(read('xiaohongshu.js').replace('__REQUEST__', request), context)();
}
const album = await resolve(normal);
assert.equal(album.video, false);
assert.deepEqual(JSON.parse(JSON.stringify(album.items)), [[image], ['https://test.xhscdn.com/second.png']]);
assert.equal((await resolve({ ...normal, noteId: 'wrong' })).error, 'empty');
assert.equal(
  (await resolve({ ...normal, imageList: [{ urlDefault: 'https://test.xhscdn.com.invalid/asset' }] })).error,
  'empty',
);
assert.equal((await resolve(normal, 'best', { redirect: root + '/login' })).error, 'login');
assert.equal((await resolve(normal, 'best', { redirect: root + '/404' })).error, 'expired');
assert.equal((await resolve(normal, 'best', { origin: 'https://example.org' })).error, 'tab');
const movie = {
  noteId: id,
  type: 'video',
  imageList: normal.imageList,
  video: {
    media: {
      stream: {
        h264: [
          { width: 1920, height: 1080, masterUrl: src },
          { width: 720, height: 1280, masterUrl: src + '?small' },
        ],
      },
    },
  },
};
assert.equal((await resolve(movie)).items[0][0], src);
assert.equal((await resolve(movie)).items[0].length, 2);
assert.equal((await resolve(movie, '720')).items[0].length, 1);
assert.equal((await resolve(movie, '720')).items[0][0], src + '?small');
assert.equal((await resolve({ ...movie, video: null })).error, 'video');

function youtube() {
  const code = read('youtube.js').replace('__VIDEO_ID__', 'abcdefghijk').replace('__JOB_KEY__', 'td_test');
  const events = {};
  const ranges = { length: 1, start: () => 0, end: () => 4 };
  class Buffer {
    buffered = ranges;
    appendBuffer() {}
  }
  class Source {
    addSourceBuffer() {
      return new Buffer();
    }
  }
  class BlobUrl extends URL {
    static createObjectURL() {
      return 'blob:local';
    }
  }
  const video = {
    duration: 4,
    paused: false,
    pause() {
      this.paused = true;
    },
    currentSrc: 'blob:local',
  };
  const state = { ad: false, videoId: 'abcdefghijk' };
  const p = {
    classList: { contains: () => state.ad },
    querySelector: () => video,
    getPlayerResponse: () => ({ playabilityStatus: { status: 'OK' }, videoDetails: state }),
  };
  const window = { MediaSource: Source, SourceBuffer: Buffer };
  window.top = window;
  const location = new URL('https://www.youtube.com/watch?v=abcdefghijk');
  const context = {
    URL: BlobUrl,
    location,
    window,
    MediaSource: Source,
    SourceBuffer: Buffer,
    btoa,
    document: {
      querySelector: () => p,
      addEventListener: (name, cb) => {
        events[name] = cb;
      },
    },
    setInterval: () => 1,
    clearInterval: () => {},
    setTimeout: () => {},
  };
  runInNewContext(code, context);
  const source = new Source();
  video.currentSrc = BlobUrl.createObjectURL(source);
  const visual = source.addSourceBuffer('video/mp4; codecs="av01"');
  const audio = source.addSourceBuffer('audio/webm; codecs="opus"');
  return { state, video, location, events, visual, audio, read: window.td_test };
}
{
  const x = youtube();
  const bytes = new Uint8Array(2 * 1024 * 1024 + 12).fill(8);
  x.visual.appendBuffer(bytes.subarray(2));
  bytes.fill(0);
  x.audio.appendBuffer(new Uint8Array([1, 2, 3]));
  const chunk = x.read('read');
  assert.equal(chunk.done, false);
  assert.equal(chunk.audio, 'AQID');
  const tail = x.read('read');
  assert.equal(tail.done, true);
  assert.equal(tail.video, btoa(String.fromCharCode(...Array(10).fill(8))));
  assert.equal(x.video.paused, true);
}
{
  const x = youtube();
  x.visual.appendBuffer(new Uint8Array([1, 2]));
  x.events.encrypted();
  const reply = x.read('read');
  assert.equal(reply.error, 'drm');
  assert.equal(reply.video, undefined);
}
{
  const x = youtube();
  x.state.ad = true;
  x.visual.appendBuffer(new Uint8Array([1, 2]));
  assert.equal(x.read('read').wait, 'ad');
  x.state.ad = false;
  assert.equal(x.read('read').video, '');
  x.location.search = '?v=another';
  assert.equal(x.read('read').error, 'tab');
}
console.log(
  'Chrome page fixtures passed: galleries, quality, redirects, media chunks, ads, DRM and tab isolation.',
);
