// Replaces the boot spinner if the app never draws (a module that failed to
// load): the page stays usable instead of spinning forever.
setTimeout(() => {
  const booting = document.querySelector('.booting');
  if (!booting) return;
  booting.textContent = 'qxp could not start — reload the page';
  booting.setAttribute('role', 'alert');
}, 10000);
