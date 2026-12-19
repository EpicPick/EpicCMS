// Standard document shared by the Delivery and Management benchmarks.
const rt = (text) => ({ type: 'doc', content: [{ type: 'paragraph', content: [{ type: 'text', text }] }] });
function block(component, fields) {
  return { id: crypto.randomUUID(), component, schemaVersion: 1, fields };
}
export function body(i) {
  return [
    block('hero', { title: `Page ${i}`, description: rt('Lorem ipsum dolor sit amet. '.repeat(3)), variant: 'dark' }),
    ...Array.from({ length: 18 }, (_, b) => block('text', {
      heading: `Section ${b}`, body: rt('Contenu de démonstration pour le benchmark. '.repeat(6)),
    })),
    block('faq', { heading: 'FAQ', items: [block('faq_item', { question: 'Q ?', answer: rt('R.') })] }),
  ];
}
