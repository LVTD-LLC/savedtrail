const copy = document.querySelector('[data-copy="mcp"]');
const promptField = document.getElementById('setup-prompt');
copy?.addEventListener('click', async () => {
  try {
    await navigator.clipboard.writeText(promptField.value);
    promptField.hidden = true;
    copy.textContent = 'Copied';
  } catch {
    promptField.hidden = false;
    promptField.focus();
    promptField.select();
    copy.textContent = 'Prompt selected';
  }
  setTimeout(() => { copy.textContent = 'Copy prompt'; }, 2000);
});
