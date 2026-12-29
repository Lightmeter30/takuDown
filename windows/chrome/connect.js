() => {
  if (location.origin !== '__ORIGIN__' || document.readyState === 'loading') return 'unavailable';
  const any = (selector, test = () => true) =>
    Array.from(document.querySelectorAll(selector)).some(
      (el) => el.getClientRects().length && getComputedStyle(el).visibility !== 'hidden' && test(el),
    );
  const label = (el) => (el.innerText || el.getAttribute('aria-label') || '').trim();
  const login = (el) => /^(sign in|log in|登\s*录|登錄|登入|立即登录)$/i.test(label(el));
  let account, signedOut;
  if (location.hostname === 'www.youtube.com') {
    account = any(
      'ytd-masthead #avatar-btn, #masthead button#avatar-btn, ytd-masthead button[aria-label="Account menu"]',
    );
    signedOut = any(
      'ytd-masthead a, ytd-masthead button, #masthead [role="button"]',
      (el) => login(el) || el.matches('a[href*="accounts.google.com/ServiceLogin"],a[href*="/signin"]'),
    );
  } else if (location.hostname === 'www.xiaohongshu.com') {
    account = any(
      '.side-bar a[href*="/user/profile/"], .channel-list a[href*="/user/profile/"], .side-bar .user, aside a[href*="/user/profile/"]',
      (el) => /^(我|Me|我的主页|个人中心)$/i.test(label(el)),
    );
    signedOut = any('.side-bar .login-btn, .channel-list button, header .login-btn, .side-bar button', login);
  } else return 'unavailable';
  return account === signedOut ? 'unavailable' : account ? 'ready' : 'login';
};
