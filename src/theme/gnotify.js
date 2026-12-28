// Runs inside Spotify, as a Spicetify extension.
(() => {
  // Gnotify rewrites colors.css when the desktop's colours change. Look at it
  // whenever the window gets attention, instead of asking all the time.
  let sheet = document.querySelector('link.userCSS[href*="colors.css"]');
  let known;
  const refresh = async () => {
    if (!sheet || document.hidden) return;
    try {
      const css = await (await fetch('/colors.css?' + Date.now(), { cache: 'no-store' })).text();
      if (css === known || !css.includes('--spice-main')) return;
      if (known !== undefined) {
        const style = document.createElement('style');
        style.className = 'userCSS';
        style.textContent = css;
        sheet.replaceWith(style);
        sheet = style;
      }
      known = css;
    } catch { /* next time */ }
  };
  refresh();
  addEventListener('focus', refresh);
  document.documentElement.addEventListener('mouseenter', refresh);

  // Looping cover videos need no decoding while nobody can see them.
  let paused = [];
  document.addEventListener('visibilitychange', () => {
    if (document.hidden) {
      paused = [...document.querySelectorAll('video')].filter((v) => v.loop && v.muted && !v.paused);
      paused.forEach((v) => v.pause());
    } else {
      paused.forEach((v) => v.isConnected && v.play().catch(() => {}));
      paused = [];
      refresh();
    }
  });
})();
