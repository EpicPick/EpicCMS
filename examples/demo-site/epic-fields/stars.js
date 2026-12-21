// Example of a custom field: a rating out of `settings.max`, saved as {"stars": 4}.
// Schema: {"key":"rating","type":"custom","url":"/epic-fields/stars.html","settings":{"max":5}}
const config = await import('/config.local.js').catch(() => import('/config.example.js')).then((m) => m.default);
const { connectField } = await import(`${config.cms}/sdk/field.js`);

const root = document.getElementById('stars');
const field = await connectField({ cms: config.cms, onValue: show });
const max = field.settings?.max ?? 5;
let stars = 0;

function show(value) {
  stars = value?.stars ?? 0;
  [...root.children].forEach((b, i) => {
    b.toggleAttribute('data-on', i < stars);
    b.setAttribute('aria-pressed', String(i + 1 === stars));
  });
}

document.documentElement.lang = field.locale;
root.setAttribute('aria-label', field.label);
for (let n = 1; n <= max; n++) {
  const button = document.createElement('button');
  button.type = 'button';
  button.textContent = '★';
  button.disabled = field.readonly;
  button.setAttribute('aria-label', `${n} sur ${max}`);
  button.addEventListener('click', () => {
    // clicking the current rating again empties the field
    const next = n === stars ? null : { stars: n };
    show(next);
    field.set(next);
  });
  root.append(button);
}
show(field.value);
