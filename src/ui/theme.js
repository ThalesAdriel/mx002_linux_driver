'use strict';
// Loaded before the page is drawn, so a chosen theme never flashes.
// A cookie, unlike localStorage, survives the port changing on every run.
const theme = /(?:^|; )mx002-theme=(light|dark)/.exec(document.cookie)?.[1];
if (theme) document.documentElement.dataset.theme = theme;
