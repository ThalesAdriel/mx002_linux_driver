'use strict';
// Loaded before the page is drawn, so a chosen theme never flashes.
// Cookies, unlike localStorage, survive the port changing on every run.
const remembered = (name) => new RegExp(`(?:^|; )mx002-${name}=([\\w-]+)`).exec(document.cookie)?.[1];
const remember = (name, value) => {
  document.cookie = `mx002-${name}=${value}; path=/; max-age=${value ? 34560000 : 0}; SameSite=Strict`;
};

const theme = remembered('theme');
if (theme) document.documentElement.dataset.theme = theme;
document.documentElement.lang = (remembered('lang') ?? navigator.language).startsWith('pt') ? 'pt-BR' : 'en';
