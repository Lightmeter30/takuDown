'use strict';
const $ = (id) => document.getElementById(id);
const mobile = !!window.Taku;
document.documentElement.classList.toggle('mobile', mobile);
const icons = {
  inbox: 'M3 14l4-10h10l4 10v6H3z M3 14h6l1 2h4l1-2h6',
  download: 'M12 3v12m-5-5 5 5 5-5M4 15v5h16v-5',
  check: 'M21 12a9 9 0 1 1-9-9 9 9 0 0 1 9 9M8 12l3 3 5-6',
  radar: 'M21 12a9 9 0 1 1-9-9m5 9a5 5 0 1 1-5-5m0 5 8-8 M13 12a1 1 0 1 1-2 0 1 1 0 1 1 2 0',
  settings:
    'M10 2h4l1 2.5 2 .9 2.5-.6 2 3.5-1.8 2v3.4l1.8 2-2 3.5-2.5-.6-2 .9L14 22h-4l-1-2.5-2-.9-2.5.6-2-3.5 1.8-2v-3.4l-1.8-2 2-3.5 2.5.6 2-.9z M15.5 12a3.5 3.5 0 1 1-7 0 3.5 3.5 0 1 1 7 0',
  pulse: 'M2 12h5l3-8 4 16 3-8h5',
  search: 'M18 10.5a7.5 7.5 0 1 1-15 0 7.5 7.5 0 0 1 15 0M16 16l5 5',
  folder: 'M3 6a2 2 0 0 1 2-2h5l2 3h7a2 2 0 0 1 2 2v9a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2z M3 10h18',
  moon: 'M21 14A9 9 0 0 1 10 3a9 9 0 1 0 11 11Z',
  sun: 'M17 12a5 5 0 1 1-10 0 5 5 0 1 1 10 0M12 2v2m0 16v2M2 12h2m16 0h2M5 5l1.5 1.5M19 19l-1.5-1.5M5 19l1.5-1.5M19 5l-1.5 1.5',
  link: 'M10 14a5 5 0 0 0 7 0l3-3a5 5 0 0 0-7-7l-2 2M14 10a5 5 0 0 0-7 0l-3 3a5 5 0 1 0 7 7l2-2',
  clipboard: 'M9 5H5v16h14V5h-4M9 3h6v4H9zM9 12h6m-6 4h4',
  magic: 'M3 18 15 6l3 3L6 21zM12 9l3 3M6 2v5M3.5 4.5h5M19 14v6m-3-3h6',
  video: 'M3 5h18v14H3zM10 9l5 3-5 3Z',
  sliders: 'M3 7h5m4 0h9M3 17h9m4 0h5M12 7a2 2 0 1 1-4 0 2 2 0 1 1 4 0M16 17a2 2 0 1 1-4 0 2 2 0 1 1 4 0',
  plus: 'M12 4v16M4 12h16',
  pause: 'M8 5v14M16 5v14',
  play: 'M6 4v16l13-8z',
  trash: 'M3 6h18M9 6V3h6v3M6 6l1 15h10l1-15M10 10v7m4-7v7',
  globe: 'M22 12a10 10 0 1 1-20 0 10 10 0 1 1 20 0M2 12h20M12 2q-9 10 0 20 9-10 0-20',
  file: 'M5 3h9l5 5v13H5zM14 3v6h5M9 13h6m-6 4h4',
  bt: 'M3 16h6v5H3zM15 16h6v5h-6zM9 3h6v5H9zM12 8v4m-6 4v-4h12v4',
  retry: 'M4 5v6h6M4 11a8 8 0 1 1 1 6',
  copy: 'M8 8h12v13H8zM4 16V3h12',
};
const icon = (k) => '<i><svg viewBox="0 0 24 24" aria-hidden="true"><path d="' + icons[k] + '"/></svg></i>';
document.querySelectorAll('[data-icon]').forEach((el) => (el.outerHTML = icon(el.dataset.icon)));
const waiters = new Map();
let seq = 0;
function deliver(msg) {
  if (msg.event === 'capture') {
    capture(msg);
    return;
  }
  if (msg.event === 'share') {
    view('all');
    $('url').value = msg.text;
    resize();
    return;
  }
  if (msg.event === 'notice') {
    toast(msg.text);
    return;
  }
  if (msg.event === 'results') {
    view('capture');
    return;
  }
  if (!waiters.has(msg.seq)) return;
  const [yes, no] = waiters.get(msg.seq);
  waiters.delete(msg.seq);
  msg.ok ? yes(msg.result) : no(Error(msg.error || '请求失败'));
}
if (!mobile) window.chrome.webview.addEventListener('message', (e) => deliver(e.data));
function send(action, fields = {}) {
  return new Promise((yes, no) => {
    const msg = { ...fields, action, seq: ++seq };
    waiters.set(seq, [yes, no]);
    if (mobile) window.Taku.post(JSON.stringify(msg));
    else window.chrome.webview.postMessage(msg);
  });
}
let toastTimer;
function toast(text) {
  $('toast').textContent = text;
  $('toast').hidden = false;
  clearTimeout(toastTimer);
  toastTimer = setTimeout(() => ($('toast').hidden = true), 3700);
}
window.addEventListener('unhandledrejection', (e) => toast(e.reason.message || String(e.reason)));
function ask(title, why, ok = '确认') {
  $('question').textContent = title;
  $('explain').textContent = why;
  $('yes').textContent = ok;
  $('modal').hidden = false;
  return new Promise((resolve) => {
    $('no').onclick = $('yes').onclick = (e) => {
      $('modal').hidden = true;
      resolve(e.currentTarget.id === 'yes');
    };
    $('no').focus();
  });
}
let current = 'all',
  data = { tasks: [] },
  items = [],
  speed = 0,
  previous = new Map(),
  points = Array(36).fill(0);
const views = { all: '全部任务', active: '下载中', done: '已完成', capture: '资源嗅探', settings: '设置' };
const statuses = {
  queued: '排队中',
  running: '下载中',
  stopping: '暂停中',
  paused: '已暂停',
  failed: '失败',
  done: '已完成',
};
const sites = {
  抖音: 'www.douyin.com',
  快手: 'www.kuaishou.com',
  小红书: 'www.xiaohongshu.com',
  哔哩哔哩: 'www.bilibili.com',
  视频号: 'channels.weixin.qq.com',
  YouTube: 'www.youtube.com',
  X: 'x.com',
  迅雷云盘: 'pan.xunlei.com',
  夸克网盘: 'pan.quark.cn',
  百度网盘: 'pan.baidu.com',
  GitHub: 'github.com',
};
const esc = (s) =>
  String(s).replace(/&/g, '&amp;').replace(/</g, '&lt;').replace(/>/g, '&gt;').replace(/"/g, '&quot;');
function format(n) {
  if (!n) return '0 B';
  const k = Math.min(4, Math.floor(Math.log(n) / Math.log(1024)));
  return (n / 1024 ** k).toFixed(k ? 1 : 0) + ' ' + ['B', 'KB', 'MB', 'GB', 'TB'][k];
}
function view(key) {
  current = key;
  $('title').textContent = views[key];
  document
    .querySelectorAll('nav button')
    .forEach((b) => b.classList.toggle('selected', b.dataset.view === key));
  $('query').value = '';
  $('query').placeholder = key === 'capture' ? '搜索资源' : '搜索任务';
  $('query').parentElement.hidden = key === 'settings';
  $('composer').hidden = !['all', 'active'].includes(key);
  $('queue').hidden = key === 'settings' || key === 'capture';
  $('prefs').hidden = key !== 'settings';
  $('sniffer').hidden = key !== 'capture';
  window.scrollTo(0, 0);
  render();
}
const chromeNames = { youtube: 'YouTube', xiaohongshu: '小红书' };
let connections = {};
let vault = {};
function showCookieSettings() {
  view('settings');
  $('cookiePanel').scrollIntoView({ block: 'center' });
}
$('cookieShortcut').onclick = showCookieSettings;
function paintVault(next) {
  vault = next;
  for (const [key, name] of Object.entries(chromeNames)) {
    const state = next[key];
    const badge = $(key + 'CookieStatus');
    badge.dataset.state = !state.present ? 'off' : state.count ? 'enabled' : 'expired';
    badge.textContent = !state.present
      ? '未导入'
      : state.unreadable
        ? '无法读取'
        : state.expired
          ? '已过期'
          : '已导入 ' + state.count + ' 条';
    const button = $(key + 'Import');
    button.textContent = state.present ? '重新导入' : '导入文件';
    button.setAttribute('aria-label', button.textContent + ' · ' + name);
    $(key + 'Forget').hidden = !state.present;
    $(key + 'Forget').setAttribute('aria-label', '删除 ' + name + ' Cookie');
  }
  showChromeHint();
}
async function changeCookies(key, op) {
  if (mobile) return;
  const name = chromeNames[key];
  const remove = op === 'remove';
  if (
    remove &&
    !(await ask(
      '删除 ' + name + ' Cookie？',
      '将删除本机加密副本，并暂停使用它的任务。原导出文件和网站登录不受影响。' +
        (connections[key] ? '新建的自动识别任务将使用已连接的 Chrome。' : ''),
      '删除',
    ))
  )
    return;
  const feedback = $('cookieFeedback');
  feedback.hidden = true;
  const buttons = document.querySelectorAll('#cookiePanel button');
  buttons.forEach((b) => (b.disabled = true));
  try {
    const next = await send('cookieVault', { op, site: key });
    if (!next) return;
    paintVault(next);
    feedback.textContent = remove
      ? '已删除 ' + name + ' 的本机 Cookie。'
      : name + ' 已导入 ' + next[key].count + ' 条 Cookie。使用「自动识别」即可下载，无需打开 Chrome。';
    feedback.hidden = false;
    await refresh();
  } catch (error) {
    feedback.textContent = error.message;
    feedback.hidden = false;
  } finally {
    buttons.forEach((b) => (b.disabled = false));
  }
}
function paintConnections(next) {
  connections = next;
  for (const [key, name] of Object.entries(chromeNames)) {
    const state = $(key + 'Status');
    state.dataset.state = next[key] ? 'enabled' : 'off';
    state.textContent = next[key] ? '已启用' : '未连接';
    $(key + 'Connect').textContent = next[key] ? '断开连接' : '连接' + (key === 'youtube' ? ' ' : '') + name;
    $(key + 'Connect').setAttribute('aria-label', (next[key] ? '断开' : '连接') + name);
  }
  showChromeHint();
}
async function chromeConnection(key) {
  if (mobile) return;
  const name = chromeNames[key],
    active = connections[key],
    label = $(key + 'Connect');
  const yes = await ask(
    active ? '断开 ' + name + ' 连接？' : '使用 Chrome 中的 ' + name + ' 账号下载？',
    active
      ? '相关的 Chrome 任务将暂停。已导入的 Cookie 和 Chrome 中的账号不受影响。'
      : '请先在 Chrome 中打开 ' +
          name +
          ' 并登录。应用将通过本机调试连接检查站点，并在你添加作品时使用当前浏览器会话。' +
          (key === 'youtube' ? '下载会打开临时播放标签页，可能产生观看记录。' : '') +
          '你可以随时断开连接。',
    active ? '断开连接' : '连接 Chrome',
  );
  if (!yes) return;
  const feedback = $('chromeFeedback');
  feedback.hidden = false;
  feedback.textContent = active ? '正在断开连接…' : '正在连接，请留意 Chrome 中的确认提示…';
  label.disabled = true;
  $('chromeHintAction').disabled = true;
  label.textContent = active ? '正在断开…' : '正在连接…';
  try {
    paintConnections(await send('chrome', { op: active ? 'disconnect' : 'connect', site: key }));
    feedback.textContent = active
      ? '已断开 ' + name
      : name +
        ' 已连接。' +
        (vault[key]?.present ? '自动识别仍优先使用导入的 Cookie。' : '自动识别将使用当前 Chrome 会话。');
    toast(feedback.textContent);
  } catch (error) {
    paintConnections(connections);
    feedback.textContent = error.message;
    $('chromeHelp').open = true;
    if (current !== 'settings') view('settings');
    $('chromePanel').scrollIntoView({ block: 'center' });
    toast(error.message);
  } finally {
    label.disabled = false;
    $('chromeHintAction').disabled = false;
  }
}
for (const key of Object.keys(chromeNames)) {
  $(key + 'Connect').onclick = () => chromeConnection(key);
  $(key + 'Import').onclick = () => changeCookies(key, 'import');
  $(key + 'Forget').onclick = () => changeCookies(key, 'remove');
}
$('copyChromeSettings').onclick = async () => {
  await send('copy', { text: 'chrome://inspect/#remote-debugging' });
  toast('地址已复制，请粘贴到 Chrome 地址栏');
};
function showChromeHint() {
  const hint = $('chromeHint');
  hint.hidden = true;
  if (mobile || $('mode').value !== 'auto') return;
  const values = $('url').value.match(/https?:\/\/[^\s]+/gi) || [];
  const keys = new Set();
  for (const value of values.slice(0, 100)) {
    try {
      const host = new URL(value).hostname;
      if (/^(?:www\.|m\.|music\.)?(?:youtube\.com|youtube-nocookie\.com|youtu\.be)$/.test(host))
        keys.add('youtube');
      if (/^(?:www\.)?(?:xiaohongshu\.com|xhslink\.com|xhslink\.cn)$/.test(host)) keys.add('xiaohongshu');
    } catch {}
  }
  if (!keys.size) return;
  const imported = [...keys].filter((k) => vault[k]?.present);
  $('cookieShortcut').hidden = imported.length > 0;
  if (imported.length) {
    const invalid = imported.filter((k) => !vault[k].count);
    const labels = (list) => list.map((k) => chromeNames[k]).join('、');
    const live = [...keys].filter((k) => !vault[k]?.present && connections[k]);
    $('chromeHintText').textContent = invalid.length
      ? labels(invalid) + ' 的 Cookie 已过期或无法读取，请重新导入。'
      : labels(imported) +
        ' 将使用导入的 Cookie。' +
        (live.length ? labels(live) + ' 将使用 Chrome。' : '可以关闭 Chrome。');
    $('chromeHintAction').textContent = '管理 Cookie';
    $('chromeHintAction').onclick = showCookieSettings;
    hint.hidden = false;
    return;
  }
  const first = Array.from(keys).find((k) => !connections[k]);
  $('chromeHintText').textContent = first
    ? '需要登录才能下载 ' + chromeNames[first] + ' 的内容？'
    : '此任务将使用 Chrome 当前登录的账号。' +
      (keys.has('youtube') ? 'YouTube 会打开临时播放页，画质跟随播放器。' : '');
  $('chromeHintAction').textContent = first ? '连接 Chrome' : '管理连接';
  $('chromeHintAction').onclick = () => {
    if (first) return chromeConnection(first);
    view('settings');
    $('chromePanel').scrollIntoView({ block: 'center' });
  };
  hint.hidden = false;
}
$('mode').addEventListener('change', showChromeHint);
document.querySelectorAll('nav button').forEach((b) => (b.onclick = () => view(b.dataset.view)));
function btn(code, title, key, id) {
  return (
    '<button data-do="' +
    code +
    '" data-id="' +
    id +
    '" aria-label="' +
    title +
    '" title="' +
    title +
    '">' +
    icon(key) +
    '</button>'
  );
}
function empty(title, tip, action = '') {
  const art = $('emptyArt').innerHTML.replace(/(front|paper)/g, '$1' + current);
  return '<div class="panel empty">' + art + '<h2>' + title + '</h2><p>' + tip + '</p>' + action + '</div>';
}
function task(t) {
  const busy = t.status === 'running' || t.status === 'queued',
    complete = t.status === 'done',
    err = t.status === 'failed';
  const measured = !!t.total || (busy && Number.isFinite(t.buffered_percent));
  const pct = t.total ? Math.min(100, (t.done / t.total) * 100) : t.buffered_percent || 0;
  const details = [
    t.imported ? t.site + ' · Cookie' : t.chrome ? t.site + ' · Chrome' : t.site,
    format(t.done) + (complete || !t.total ? '' : ' / ' + format(t.total)),
    t.message,
  ];
  if (busy && t.rate > 0) details.splice(2, 0, format(t.rate) + '/s');
  let control = complete
    ? btn('reveal', mobile ? '导出到系统下载目录' : '定位文件', mobile ? 'download' : 'folder', t.id)
    : busy
      ? btn('pause', '暂停', 'pause', t.id)
      : t.status === 'stopping'
        ? ''
        : btn('resume', err ? '重试' : '继续', err ? 'retry' : 'play', t.id);
  if (!mobile && err && t.kind === 'media' && Object.values(chromeNames).includes(t.site)) {
    const key = Object.keys(chromeNames).find((k) => chromeNames[k] === t.site);
    if (t.imported) control += btn('manageCookies', '管理已导入的 Cookie', 'globe', t.id);
    else if (vault[key]?.present) control += btn('cookieRetry', '改用已导入的 Cookie 下载', 'globe', t.id);
    else if (!t.chrome) control += btn('chromeRetry', '通过 Chrome 登录下载', 'globe', t.id);
  }
  if (err && t.kind !== 'torrent' && !['百度网盘 API', '夸克网盘'].includes(t.site))
    control += btn('inspect', '尝试网页嗅探', 'radar', t.id);
  if (!busy && t.status !== 'stopping') control += btn('remove', '移除记录', 'trash', t.id);
  return (
    '<div class="row panel ' +
    t.status +
    '"><div class="tile ' +
    t.kind +
    '">' +
    icon(t.kind === 'media' ? 'video' : t.kind === 'torrent' ? 'bt' : 'file') +
    '</div><div class="details"><strong title="' +
    esc(t.name) +
    '">' +
    esc(t.name) +
    '</strong>' +
    (!complete && !err
      ? '<div class="track"><div ' +
        (measured ? 'style="width:' + pct + '%"' : 'class="unknown"') +
        '></div></div>'
      : '') +
    '<div class="info" title="' +
    esc(t.message) +
    '">' +
    esc(details.join('  ·  ')) +
    '</div></div><div class="state">' +
    (t.status === 'running' && measured ? pct.toFixed(1) + '%' : statuses[t.status]) +
    '</div><div class="actions">' +
    control +
    '</div></div>'
  );
}
function render() {
  const jobs = data.tasks;
  const completed = jobs.filter((t) => t.status === 'done').length;
  $('count-all').textContent = jobs.length;
  $('count-active').textContent = jobs.length - completed;
  $('count-done').textContent = completed;
  $('count-capture').textContent = items.length;
  $('count-capture').hidden = !items.length;
  if (current === 'settings') return;
  const query = $('query').value.trim().toLowerCase();
  if (current === 'capture') {
    showResources(query);
    return;
  }
  const visible = jobs
    .filter(
      (t) =>
        (current === 'all' || (current === 'done') === (t.status === 'done')) &&
        (t.name + ' ' + t.site).toLowerCase().includes(query),
    )
    .reverse();
  $('n').textContent = visible.length;
  const canPause = jobs.some((t) => ['running', 'queued'].includes(t.status));
  $('batch').hidden = current === 'done';
  $('batch').disabled = !canPause && !jobs.some((t) => ['failed', 'paused'].includes(t.status));
  $('batch').innerHTML = canPause ? icon('pause') + '全部暂停' : icon('play') + '全部继续';
  $('batch').dataset.cmd = canPause ? 'pauseAll' : 'resumeAll';
  $('clear').disabled = !completed;
  $('clear').hidden = current === 'active';
  let content = visible.map(task).join('');
  if (!content) {
    if (query) content = empty('找不到匹配的任务', '试试其他文件名或站点名称');
    else if (current === 'done') content = empty('还没有完成的任务', '下载完成后，你可以在这里找到文件');
    else
      content = empty(
        current === 'all' ? '还没有下载任务' : '当前没有进行中的任务',
        '粘贴链接开始下载，也可以导入种子或查找网页资源',
        '<button data-do="capture">' + icon('radar') + '试试资源嗅探</button>',
      );
  }
  if ($('tasks')._html !== content) {
    $('tasks').innerHTML = content;
    $('tasks')._html = content;
  }
}
let loading = false;
async function refresh() {
  if (loading) return;
  loading = true;
  try {
    data = await send('list');
    const now = performance.now(),
      next = new Map();
    speed = 0;
    for (const t of data.tasks) {
      const last = previous.get(t.id);
      t.rate = 0;
      if (t.status === 'running') {
        if (last && now > last.time)
          t.rate = Math.max(0, Math.round(((t.done - last.done) * 1000) / (now - last.time)));
        speed += t.rate;
        next.set(t.id, { time: now, done: t.done });
      }
    }
    previous = next;
    points.push(speed);
    points.shift();
    const max = Math.max(...points, 1),
      line = points
        .map((v, i) => (i ? 'L' : 'M') + ((i * 170) / 35).toFixed(2) + ' ' + (40 - (36 * v) / max).toFixed(2))
        .join('');
    $('chart').setAttribute('d', line);
    $('area').setAttribute('d', line + 'L170 44H0Z');
    $('mobileSpeed').textContent = $('speed').textContent = format(speed) + '/s';
    $('path').textContent = data.output;
    $('limit').value = data.limit;
    $('mediaState').textContent = data.media ? 'yt-dlp 与 FFmpeg 已就绪' : '等待媒体组件就绪';
    $('warning').hidden = !data.warning;
    $('warning').textContent = data.warning;
    render();
  } finally {
    loading = false;
  }
}
function resize() {
  showChromeHint();
  const el = $('url');
  el.placeholder = innerWidth < 550 ? '粘贴链接或分享文本' : '粘贴下载链接、磁力链接或分享文本';
  el.style.height = 'auto';
  el.style.height = (el.value ? Math.min(118, el.scrollHeight) : 36) + 'px';
}
window.addEventListener('resize', resize);
resize();
async function browse(url) {
  if (!/^https?:\/\//i.test(url)) throw Error('仅可浏览 HTTP 或 HTTPS 网页');
  $('page').value = url;
  view('capture');
  await send('browse', { url });
}
async function start() {
  const el = $('url');
  if (!el.value.trim()) {
    el.focus();
    toast('请先粘贴链接或分享文本');
    return;
  }
  $('start').disabled = true;
  try {
    const list = await send('parse', { text: el.value, mode: $('mode').value });
    if (
      list.length === 1 &&
      $('mode').value === 'auto' &&
      list[0].site === '抖音' &&
      $('quality').value === 'best'
    ) {
      const src = list[0];
      view('capture');
      $('page').value = src.url;
      if (await catalog({ type: 'douyin', url: src.url })) {
        el.value = '';
        resize();
        return;
      }
      toast('分享页未提供公开地址，正在尝试媒体解析');
      $('catalog').hidden = true;
      view('all');
    }
    const pages = list.filter((t) => t.kind === 'browser');
    if (pages.length > 1) throw Error('每次请只打开一个需要网页嗅探的地址');
    if (
      list.some((t) => t.kind === 'torrent') &&
      !(await ask(
        '开始 BT 下载？',
        '下载期间会与其他节点交换分片并公开网络地址，完成后自动停止。',
        '开始下载',
      ))
    )
      return;
    let count = 0,
      failures = [];
    for (const src of list) {
      if (src.kind === 'browser') continue;
      try {
        await send('add', {
          url: src.input,
          mode: $('mode').value,
          quality: $('quality').value,
          threads: +$('threads').value,
          name: list.length === 1 ? $('name').value : '',
          hash: list.length === 1 ? $('hash').value : '',
        });
        count++;
      } catch (e) {
        failures.push(e.message);
      }
    }
    if (!failures.length) {
      el.value = '';
      $('hash').value = $('name').value = '';
      resize();
    }
    if (pages.length) {
      const src = pages[0];
      if (src.site === 'GitHub' && src.url.includes('/releases') && $('mode').value === 'auto') {
        view('capture');
        $('page').value = src.url;
        await catalog({ type: 'github', url: src.url });
      } else if (src.site === '快手' && $('mode').value === 'auto') {
        view('capture');
        $('page').value = src.url;
        await catalog({ type: 'kuaishou', url: src.url });
      } else await browse(src.url);
    }
    if (count || failures.length)
      toast(
        '已添加 ' +
          count +
          ' 个任务' +
          (failures.length ? '，' + failures.length + ' 个失败。' + failures[0] : ''),
      );
    await refresh();
  } finally {
    $('start').disabled = false;
  }
}
function capture(m) {
  if (!/^https?:\/\//i.test(m.url) || items.some((x) => x.url === m.url)) return;
  let u;
  try {
    u = new URL(m.url);
  } catch {
    return;
  }
  const path = u.pathname.toLowerCase(),
    type = (m.mime || '').toLowerCase();
  let tag = m.page
    ? '网页'
    : /mpegurl|dash\+xml/.test(type) || /\.(m3u8|mpd)$/.test(path)
      ? '清单'
      : type.startsWith('video/') || /\.(mp4|mkv|flv|webm|mov|m4v|avi|m4s|ts)$/.test(path)
        ? '视频'
        : type.startsWith('audio/') || /\.(mp3|flac|m4a|wav|aac|ogg|opus)$/.test(path)
          ? '音频'
          : type.startsWith('image/') || /\.(png|gif|jpg|jpeg|webp|avif)$/.test(path)
            ? '图片'
            : '文件';
  let name = u.pathname.split('/').pop() || u.host;
  try {
    name = decodeURIComponent(name);
  } catch {}
  items.push({ ...m, tag, name, host: u.host });
  if (items.length > 500) items.shift();
  if (!renderCapture) {
    renderCapture = requestAnimationFrame(() => {
      renderCapture = 0;
      render();
    });
  }
}
let renderCapture = 0;
function showResources(query) {
  const kind = $('filter').value;
  const results = items
    .map((m, i) => ({ ...m, i }))
    .filter(
      (m) => (kind === '全部类型' || kind === m.tag) && (m.host + ' ' + m.name).toLowerCase().includes(query),
    );
  results.sort((a, b) => Number(a.tag === '图片') - Number(b.tag === '图片') || b.size - a.size || b.i - a.i);
  $('foundN').textContent = results.length;
  const content =
    results
      .map(
        (m) =>
          '<div class="panel row"><div class="tile">' +
          icon(m.tag === '网页' ? 'globe' : m.tag === '视频' ? 'video' : 'file') +
          '</div><div class="details"><strong>' +
          esc(m.name) +
          '</strong><div class="info">' +
          esc(m.host) +
          ' · ' +
          (m.size > 0 ? format(m.size) : '大小未知') +
          '</div></div>' +
          '<div class="state">' +
          m.tag +
          '</div><div class="actions">' +
          btn('save', m.tag === '网页' ? '尝试媒体解析' : '下载', 'download', m.i) +
          btn('copy', '复制资源链接', 'copy', m.i) +
          '</div></div>',
      )
      .join('') ||
    empty(items.length ? '没有匹配的资源' : '等待网页资源', '打开网页后，媒体和可下载文件将出现在这里');
  if ($('resources')._html !== content) {
    $('resources').innerHTML = content;
    $('resources')._html = content;
  }
}
async function respond(e) {
  const b = e.target.closest('button[data-do]');
  if (!b) return;
  const id = b.dataset.id,
    action = b.dataset.do;
  if (action === 'capture') return view('capture');
  if (action === 'manageCookies') return showCookieSettings();
  if (action === 'cookieRetry') {
    await send('resume', { id, useImported: true });
    return refresh();
  }
  if (action === 'resume' && !mobile) {
    const task = data.tasks.find((t) => t.id === id);
    const key = Object.keys(chromeNames).find((k) => chromeNames[k] === task?.site);
    if (task?.imported && !vault[key]?.count) {
      showCookieSettings();
      toast('请重新导入 ' + chromeNames[key] + ' Cookie 后继续');
      return;
    }
    if (task?.chrome && key && !connections[key]) {
      if (
        vault[key]?.present &&
        (await ask('改用导入的 Cookie 继续？', '此任务原先使用的 Chrome 连接已断开。', '使用 Cookie'))
      ) {
        await send('resume', { id, useImported: true });
        return refresh();
      }
      if (vault[key]?.present) return;
      await chromeConnection(key);
      if (!connections[key]) return;
    }
  }
  if (action === 'chromeRetry') {
    const task = data.tasks.find((t) => t.id === id);
    const key = Object.keys(chromeNames).find((k) => chromeNames[k] === task?.site);
    if (!key) return;
    if (!connections[key]) await chromeConnection(key);
    if (connections[key]) {
      await send('resume', { id, useChrome: true });
      await refresh();
    }
    return;
  }
  if (action === 'inspect') return browse(await send('link', { id }));
  if (action === 'save' || action === 'copy') {
    const m = items[+id];
    if (action === 'copy') {
      await send('copy', { text: m.url });
      toast('链接已复制');
      return;
    }
    const mode = ['清单', '网页'].includes(m.tag) ? 'media' : 'file';
    await send('add', {
      url: m.url,
      mode,
      referer: m.referer || '',
      session: $('useCookie').checked,
      quality: $('quality').value,
      threads: +$('threads').value,
    });
    toast('已添加下载任务');
    await refresh();
    view('active');
    return;
  }
  if (
    action === 'remove' &&
    !(await ask('移除这条记录？', '未完成的临时分片将同时清理，已下载的文件会保留。', '移除'))
  )
    return;
  await send(action, { id });
  await refresh();
}
$('tasks').onclick = respond;
$('resources').onclick = respond;
$('url').oninput = resize;
$('url').onkeydown = (e) => {
  if (e.key === 'Enter' && !e.shiftKey && !e.isComposing) {
    e.preventDefault();
    start();
  }
};
$('start').onclick = start;
$('paste').onclick = async () => {
  $('url').value = await send('paste');
  resize();
  $('url').focus();
};
$('tune').onclick = () => {
  $('advanced').hidden = !$('advanced').hidden;
  $('tune').classList.toggle('on', !$('advanced').hidden);
};
$('query').oninput = render;
$('filter').onchange = render;
$('batch').onclick = async () => {
  await send($('batch').dataset.cmd);
  await refresh();
};
$('clear').onclick = async () => {
  if (await ask('清除已完成记录？', '下载文件会保留在原来的目录。', '清除')) {
    await send('clear');
    await refresh();
  }
};
$('reset').onclick = () => {
  items = [];
  render();
};
$('browse').onclick = async () => {
  const list = await send('parse', { text: $('page').value, mode: 'browser' });
  await browse(list[0].url);
};
$('page').onkeydown = (e) => {
  if (e.key === 'Enter') $('browse').click();
};
let listing = null,
  listingBusy = false;
async function catalog(params) {
  if (listingBusy) return;
  listingBusy = true;
  const quark = params.type === 'quark',
    cloud = params.type === 'baidu' || quark;
  $('catalog').hidden = false;
  $('entries').innerHTML = '';
  $('catalogTitle').textContent = '正在读取文件列表…';
  $('saveAlbum').hidden = true;
  $('pager').hidden = $('up').hidden = true;
  $('closeCatalog').disabled = true;
  try {
    const result = await send('catalog', params);
    listing = {
      type: params.type,
      dir: params.dir || '/',
      offset: params.offset || 0,
      items: result.items,
      parents: params.parents || [],
      label: params.label || '我的文件',
    };
    $('catalogTitle').textContent = quark
      ? '夸克 · ' + listing.label
      : cloud
        ? '百度网盘 · ' + listing.dir
        : params.type === 'github'
          ? 'GitHub · ' + result.title
          : result.title;
    $('closeCatalog').textContent = cloud ? '断开连接' : '关闭';
    const isAlbum = ['douyin', 'kuaishou'].includes(params.type) && result.items.length > 1;
    $('saveAlbum').hidden = !isAlbum;
    if (isAlbum) {
      $('saveAlbum').textContent = '全部下载 (' + result.items.length + ')';
      $('saveAlbum').disabled = false;
    }
    $('up').hidden = !cloud || (quark ? !listing.parents.length : listing.dir === '/');
    $('pager').hidden = !cloud || (!listing.offset && result.items.length < 100);
    $('prev').disabled = !listing.offset;
    $('next').disabled = result.items.length < 100;
    $('entries').innerHTML =
      result.items
        .map(
          (m, i) =>
            '<div class="panel row"><div class="tile">' +
            icon(m.dir ? 'folder' : 'file') +
            '</div><div class="details"><strong title="' +
            esc(m.name) +
            '">' +
            esc(m.name) +
            '</strong><div class="info">' +
            (m.dir ? '文件夹' : m.size == null ? '大小未知' : format(m.size)) +
            (m.hash ? ' · SHA-256' : '') +
            '</div></div><div class="actions">' +
            btn('asset', m.dir ? '打开目录' : '下载', m.dir ? 'folder' : 'download', i) +
            '</div></div>',
        )
        .join('') || '<p>当前目录为空</p>';
    if (cloud) {
      $('token').value = '';
      $('authorization').hidden = true;
    }
    return true;
  } catch (e) {
    $('catalogTitle').textContent = '读取失败';
    $('entries').textContent = e.message;
  } finally {
    listingBusy = false;
    $('closeCatalog').disabled = false;
  }
}
$('github').onclick = async () => {
  const url = $('page').value.trim();
  if (!url) {
    $('page').focus();
    toast('先在上方填写 GitHub 仓库或发行版地址');
    return;
  }
  const parsed = new URL(url);
  if (parsed.hostname !== 'github.com') throw Error('请输入 GitHub 仓库或 Release 页面地址');
  let parts = parsed.pathname.split('/').filter(Boolean);
  if (parts.length === 2) parts.push('releases');
  await catalog({ type: 'github', url: 'https://github.com/' + parts.join('/') });
};
$('baidu').onclick = () => {
  $('authorization').hidden = !$('authorization').hidden;
  if (!$('authorization').hidden) $('token').focus();
};
$('quark').onclick = async () => {
  if (
    !(await ask(
      '读取夸克网盘文件？',
      '请先通过上方「夸克网盘」在内置浏览器登录。连接后会使用该站的登录状态列出你的文件，下载时向夸克请求临时链接。',
      '连接',
    ))
  )
    return;
  await catalog({ type: 'quark', dir: '0' });
};
$('connect').onclick = () => catalog({ type: 'baidu', dir: '/', token: $('token').value.trim() });
$('closeCatalog').onclick = async () => {
  listing = null;
  $('catalog').hidden = true;
  $('entries').innerHTML = '';
  $('token').value = '';
  await send('disconnect');
};
$('up').onclick = () =>
  listing.type === 'quark'
    ? catalog({
        type: 'quark',
        ...listing.parents[listing.parents.length - 1],
        parents: listing.parents.slice(0, -1),
      })
    : catalog({ type: 'baidu', dir: listing.dir.slice(0, listing.dir.lastIndexOf('/')) || '/' });
function paginate(delta) {
  const { type, dir, offset, parents, label } = listing;
  return catalog({ type, dir, label, parents, offset: Math.max(0, offset + delta) });
}
$('prev').onclick = () => paginate(-100);
$('next').onclick = () => paginate(100);
function queueAsset(m, type) {
  return send('add', {
    url: m.url,
    mode: 'file',
    name: m.name,
    fsid: m.fsid,
    fid: m.fid,
    hash: m.hash,
    referer: m.referer,
    shareSite: type,
    threads: +$('threads').value,
  });
}
$('saveAlbum').onclick = async () => {
  const album = listing;
  if (!album || !['douyin', 'kuaishou'].includes(album.type)) return;
  if (
    !(await ask(
      '下载整组资源？',
      '将按顺序添加 ' + album.items.length + ' 个文件，按设置中的并发数下载。',
      '加入队列',
    ))
  )
    return;
  $('saveAlbum').disabled = true;
  let count = 0,
    firstError = '';
  try {
    for (const item of album.items) {
      try {
        await queueAsset(item, album.type);
        count++;
      } catch (e) {
        if (!firstError) firstError = e.message;
      }
    }
    await refresh();
    toast('已添加 ' + count + ' 个文件' + (firstError ? '。' + firstError : ''));
  } finally {
    if (album === listing) $('saveAlbum').disabled = false;
  }
};
$('entries').onclick = async (e) => {
  const b = e.target.closest('button[data-do]');
  if (!b || !listing) return;
  const m = listing.items[+b.dataset.id];
  if (m.dir && listing.type === 'quark') {
    const { dir, label, offset, parents } = listing;
    return catalog({
      type: 'quark',
      dir: m.fid,
      label: m.name,
      parents: parents.concat({ dir, label, offset }),
    });
  }
  if (m.dir) return catalog({ type: 'baidu', dir: m.path });
  await queueAsset(m, listing.type);
  toast('已添加到下载队列');
  await refresh();
};
for (const [name, host] of Object.entries(sites)) {
  const el = document.createElement('button');
  el.textContent = name;
  el.onclick = () => browse('https://' + host + '/');
  $('sites').appendChild(el);
}
$('torrent').onclick = async () => {
  if (await ask('导入种子文件？', 'BT 下载会向其他节点公开网络地址，下载期间可能上传分片。', '选择文件')) {
    await send('torrent');
    await refresh();
  }
};
$('folder').onclick = () => send('folder');
$('choose').onclick = async () => {
  await send('choose');
  await refresh();
};
$('limit').onchange = () => send('settings', { limit: +$('limit').value });
$('wipe').onclick = async () => {
  if (listingBusy) {
    toast('请等待读取文件列表完成');
    return;
  }
  if (
    !(await ask(
      '清除内置浏览器数据？',
      '内置浏览器会退出登录并断开网盘。正在传输的请求和未完成的下载链接会保留。' +
        (mobile ? '' : '此操作不影响已导入的 Cookie 和 Chrome 连接。'),
      '清除',
    ))
  )
    return;
  await send('wipe');
  items = [];
  listing = null;
  $('catalog').hidden = $('authorization').hidden = true;
  $('entries').textContent = $('token').value = $('page').value = '';
  $('resources').innerHTML = $('resources')._html = '';
  render();
  toast('内置浏览器数据已清除');
};
function theme(dark) {
  document.documentElement.classList.toggle('dark', dark);
  $('theme').innerHTML = icon(dark ? 'sun' : 'moon');
}
$('theme').onclick = () => {
  const dark = !document.documentElement.classList.contains('dark');
  theme(dark);
  send('preference', { key: 'dark', value: String(dark) });
};
$('defaultThreads').innerHTML = $('threads').innerHTML;
$('defaultThreads').onchange = () => {
  const value = $('defaultThreads').value;
  $('threads').value = value;
  send('preference', { key: 'threads', value });
};
$('useCookie').onchange = () => send('preference', { key: 'cookie', value: String($('useCookie').checked) });
document.addEventListener('keydown', (e) => {
  if (e.key === 'Escape' && !$('modal').hidden) $('no').click();
});
(async () => {
  const opts = await send('preferences');
  if (!mobile) {
    paintVault(await send('cookieVault', { op: 'get' }));
    paintConnections(await send('chrome', { op: 'get' }));
  }
  theme(opts.dark === 'true');
  $('defaultThreads').value = $('threads').value = opts.threads || '6';
  $('useCookie').checked = opts.cookie !== 'false';
  await refresh();
  setInterval(refresh, 900);
  await send('ready');
})();
