'use strict';

const thoughts = [
  '比起等待灵感，不如先开始五分钟。',
  '把复杂的事写下来，第一步就清楚了一点。',
  '今天的小进展，也算数。',
  '做个有趣的人，也做点有用的事。',
  '允许自己慢一点，但别忘了出发。',
];
let thoughtIndex = 0;
const thoughtText = document.querySelector('#thought-text');
document.querySelector('#next-thought').addEventListener('click', () => {
  thoughtIndex = (thoughtIndex + 1) % thoughts.length;
  thoughtText.textContent = thoughts[thoughtIndex];
  thoughtText.classList.remove('changed');
  requestAnimationFrame(() => thoughtText.classList.add('changed'));
});
document.querySelector('#year').textContent = new Date().getFullYear();
document.querySelector('#back-to-top').addEventListener('click', event => {
  event.preventDefault();
  window.scrollTo({top:0, behavior:matchMedia('(prefers-reduced-motion: reduce)').matches ? 'instant' : 'smooth'});
  document.querySelector('.brand').focus({preventScroll:true});
});

const art = document.querySelector('.hero-art');
if (matchMedia('(hover: hover) and (prefers-reduced-motion: no-preference)').matches) {
  art.addEventListener('pointermove', event => {
    const bounds = art.getBoundingClientRect();
    art.style.setProperty('--dx', ((event.clientX - bounds.left) / bounds.width - .5) * 12 + 'px');
    art.style.setProperty('--dy', ((event.clientY - bounds.top) / bounds.height - .5) * 12 + 'px');
  });
  art.addEventListener('pointerleave', () => {
    art.style.setProperty('--dx', '0px');
    art.style.setProperty('--dy', '0px');
  });
}
