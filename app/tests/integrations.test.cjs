const assert = require('node:assert/strict');
const { readFileSync } = require('node:fs');
const { join } = require('node:path');
const { test } = require('node:test');
const vm = require('node:vm');

const source = readFileSync(join(__dirname, '../assets/integrations.js'), 'utf8');

test('Copy prompt writes the whole setup instruction and selects it when clipboard access fails', async () => {
    let click, reset, copied, selected;
    const field = {
        value: 'Configure MCP at https://example.com/mcp and sign in.',
        hidden: true, focus() {}, select() { selected = this.value; },
    };
    const button = { addEventListener(event, callback) { assert.equal(event, 'click'); click = callback; } };
    const navigator = { clipboard: { async writeText(text) { copied = text; } } };
    vm.runInNewContext(source, {
        document: { querySelector: () => button, getElementById: () => field },
        navigator, setTimeout(callback) { reset = callback; },
    });
    await click();
    assert.equal(copied, field.value);
    assert.equal(button.textContent, 'Copied');
    reset();
    assert.equal(button.textContent, 'Copy prompt');
    delete navigator.clipboard;
    await click();
    assert.equal(field.hidden, false);
    assert.equal(selected, field.value);
});
