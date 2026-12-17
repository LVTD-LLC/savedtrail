const copy = document.querySelector('[data-copy="mcp"]');
copy?.addEventListener('click', async () => {
  const url = copy.previousElementSibling;
  try {
    await navigator.clipboard.writeText(url.textContent);
    copy.textContent = 'Copied';
  } catch {
    const range = document.createRange();
    range.selectNodeContents(url);
    const selection = window.getSelection();
    selection.removeAllRanges();
    selection.addRange(range);
    copy.textContent = 'URL selected';
  }
  setTimeout(() => { copy.textContent = 'Copy URL'; }, 2000);
});
