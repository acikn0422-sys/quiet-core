// Pure audit contract validator. Not imported by the application.
const slots = new Set(['sidebar.bottom', 'right.panel']);
const caps = new Set(['player.read', 'queue.read', 'library.read']);
const idPattern = /^[a-z][a-z0-9-]*\.[a-z][a-z0-9-]*$/;
export function validateRegistry(definitions) {
 const errors = [], seen = new Set();
 if (!Array.isArray(definitions)) return ['registry must be an array'];
 definitions.forEach((d, i) => {
  if (!d || typeof d !== 'object') { errors.push(`${i}: invalid definition`); return; }
  if (typeof d.id !== 'string' || !idPattern.test(d.id)) errors.push(`${i}: invalid id`);
  if (seen.has(d.id)) errors.push(`${i}: duplicate id`); seen.add(d.id);
  if (d.apiVersion !== 1) errors.push(`${i}: incompatible apiVersion`);
  if (typeof d.name !== 'string' || !d.name.trim() || typeof d.description !== 'string') errors.push(`${i}: invalid labels`);
  if (typeof d.defaultEnabled !== 'boolean') errors.push(`${i}: invalid enabled flag`);
  if (!Array.isArray(d.supportedSlots) || !d.supportedSlots.length || d.supportedSlots.some(s => !slots.has(s)) || new Set(d.supportedSlots).size !== d.supportedSlots.length) errors.push(`${i}: illegal slots`);
  if (!slots.has(d.defaultSlot) || !(Array.isArray(d.supportedSlots) && d.supportedSlots.includes(d.defaultSlot))) errors.push(`${i}: illegal default slot`);
  if (!Array.isArray(d.capabilities) || d.capabilities.some(c => !caps.has(c)) || new Set(d.capabilities).size !== d.capabilities.length) errors.push(`${i}: illegal capabilities`);
  if (typeof d.Component !== 'function') errors.push(`${i}: expected function/class component`);
 });
 return errors;
}
