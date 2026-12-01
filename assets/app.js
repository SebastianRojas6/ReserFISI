// Mejora progresiva: la navegación y todos los formularios funcionan sin JS.
window.addEventListener('pagereveal', event => {
  // Evita repetir la entrada CSS sobre la captura de una transición nativa.
  document.documentElement.toggleAttribute('data-page-transition', Boolean(event.viewTransition));
});

for (const anchor of document.querySelectorAll('.tooltip-anchor')) {
  const reset = () => anchor.removeAttribute('data-tooltip-dismissed');
  anchor.addEventListener('pointerenter', reset);
  anchor.addEventListener('focusin', reset);
}

document.documentElement.classList.add('js');

const url = new URL(window.location.href);
if (url.searchParams.has('notice')) {
  url.searchParams.delete('notice');
  url.searchParams.delete('id');
  history.replaceState(null, '', url.pathname + (url.searchParams.size ? `?${url.searchParams}` : '') + url.hash);
}

const dialog = document.querySelector('[role="dialog"]');
if (dialog) {
  document.body.classList.add('modal-open');
  for (const element of document.querySelectorAll('body > header, body > main, body > footer, .skip-link')) element.inert = true;
  const close = dialog.querySelector('.modal-close');
  const focusable = () => [...dialog.querySelectorAll('a[href], button, input:not([type="hidden"]), select')].filter(el => !el.disabled && el.offsetParent !== null);
  (dialog.querySelector('.form-message[data-error]') || dialog.querySelector('input:not([type="hidden"])') || dialog).focus();
  document.addEventListener('keydown', event => {
    if (event.key === 'Escape') close?.click();
    if (event.key !== 'Tab') return;
    const elements = focusable();
    const first = elements[0];
    const last = elements.at(-1);
    if (event.shiftKey && document.activeElement === first) { event.preventDefault(); last.focus(); }
    else if (!event.shiftKey && document.activeElement === last) { event.preventDefault(); first.focus(); }
  });
  dialog.parentElement.addEventListener('click', event => {
    if (event.target === dialog.parentElement) close?.click();
  });
} else {
  const notice = document.querySelector('.notice');
  if (notice) {
    window.addEventListener('load', () => requestAnimationFrame(() => {
      notice.focus({ preventScroll: true });
      notice.scrollIntoView({ block: 'start', behavior: 'instant' });
    }));
  }
}

for (const button of document.querySelectorAll('.toggle-password')) {
  const input = document.getElementById(button.getAttribute('aria-controls'));
  if (!input) continue;
  button.hidden = false;
  button.addEventListener('click', () => {
    const show = input.type === 'password';
    input.type = show ? 'text' : 'password';
    button.setAttribute('aria-pressed', String(show));
    button.setAttribute('aria-label', show ? 'Ocultar contraseña' : 'Mostrar contraseña');
    input.focus();
  });
}

const newPassword = document.querySelector('#new-password');
const confirmPassword = document.querySelector('#password-confirm');
if (newPassword && confirmPassword) {
  const match = () => confirmPassword.setCustomValidity(confirmPassword.value && confirmPassword.value !== newPassword.value ? 'Las contraseñas no coinciden.' : '');
  newPassword.addEventListener('input', match);
  confirmPassword.addEventListener('input', match);
}

const profile = document.querySelector('.profile-menu');
document.addEventListener('keydown', event => {
  if (event.key !== 'Escape') return;
  const hover = matchMedia('(any-hover: hover)').matches ? ':hover, ' : '';
  const hints = document.querySelectorAll(`.tooltip-anchor:not([data-tooltip-dismissed]):is(${hover}:has(> :focus-visible))`);
  if (hints.length) {
    for (const hint of hints) hint.setAttribute('data-tooltip-dismissed', '');
  } else if (profile?.open && profile.contains(document.activeElement)) {
    profile.open = false;
    profile.querySelector('summary').focus();
  }
});

const schedule = document.querySelector('.schedule-scroll[data-today="true"]');
if (schedule) {
  const hour = Number(new Intl.DateTimeFormat('en-GB', { timeZone: 'America/Lima', hour: '2-digit', hourCycle: 'h23' }).format(new Date()));
  const rows = [...schedule.querySelectorAll('tbody tr')];
  const row = rows.find(row => Number(row.querySelector('th').textContent.slice(0, 2)) >= hour);
  if (row) schedule.scrollTop = row.offsetTop - rows[0].offsetTop;
}

const exploreDate = document.querySelector('#explore-date');
if (exploreDate) {
  exploreDate.addEventListener('change', () => {
    if (exploreDate.value && exploreDate.checkValidity()) exploreDate.form.requestSubmit();
  });
}

const bookingDate = document.querySelector('#booking-date');
if (bookingDate) {
  bookingDate.addEventListener('change', () => {
    if (!bookingDate.value || !bookingDate.checkValidity()) return;
    const dateForm = bookingDate.form;
    const purpose = document.querySelector('#purpose');
    const attendees = document.querySelector('#attendees');
    if (purpose) dateForm.elements.purpose.value = purpose.value;
    if (attendees) dateForm.elements.attendees.value = attendees.value;
    dateForm.requestSubmit();
  });
}

const start = document.querySelector('#start');
const end = document.querySelector('#end');
if (start && end) {
  const minutes = value => Number(value.slice(0, 2)) * 60 + Number(value.slice(3));
  const row = start.closest('[data-busy]');
  const busy = (row?.dataset.busy || '')
    .split(',')
    .filter(Boolean)
    .map(range => range.split('-').map(Number));
  const updateEnd = () => {
    const from = minutes(start.value);
    for (const option of end.options) {
      const to = minutes(option.value);
      const difference = to - from;
      const crosses = busy.some(([busyFrom, busyTo]) => busyFrom < to && busyTo > from);
      option.disabled = option.dataset.blocked === 'true' || difference < 30 || difference > 180 || crosses;
    }
    if (end.selectedOptions[0]?.disabled) {
      const enabled = [...end.options].filter(option => !option.disabled);
      const hour = enabled.find(option => minutes(option.value) - from === 60);
      end.value = (hour || enabled.at(-1))?.value || '';
    }
  };
  start.addEventListener('change', updateEnd);
  updateEnd();
}

for (const form of document.querySelectorAll('form[method="post"]')) {
  form.addEventListener('submit', event => {
    if (form.dataset.submitting) { event.preventDefault(); return; }
    if (form.dataset.confirm && !window.confirm(form.dataset.confirm)) { event.preventDefault(); return; }
    form.dataset.submitting = 'true';
    for (const input of form.querySelectorAll('.password-field input')) input.type = 'password';
    const button = form.querySelector('button[type="submit"]');
    if (button) { button.disabled = true; button.textContent = 'Un momento…'; }
    form.setAttribute('aria-busy', 'true');
  });
}
// Restaura los formularios si el navegador recupera la página de su caché.
window.addEventListener('pageshow', event => { if (event.persisted) window.location.reload(); });
