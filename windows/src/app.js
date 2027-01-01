// Runs in the page before its own scripts. Adds the app's update button to the sidebar and to Settings,
// and shows site changes.
if (window === top) addEventListener("DOMContentLoaded", () => {
  const send = word => window.ipc.postMessage("app:" + word);
  const settings = document.querySelector('#dtSidebarFoot [data-view="settingsSheet"]');
  const groups = document.querySelectorAll("#settingsSheet .setGroup");
  const shown = [];

  if (settings) {
    const button = document.createElement("button");
    button.className = "dtNavBtn";
    button.dataset.view = "appUpdate";
    button.innerHTML = `
      <svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.9" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M19.5 12a7.5 7.5 0 1 1-2.2-5.3L19.5 9"/><path d="M19.5 4.5V9H15"/></svg>
      <span style="text-align:left"><span class="appLabel" style="display:block"></span><small class="appNote" style="display:block;color:var(--dim);font-size:12px;font-weight:400"></small></span>`;
    settings.before(button);
    shown.push(button);
  }
  if (groups.length) {
    const group = document.createElement("div");
    group.className = "setGroup";
    group.innerHTML = `
      <div class="setLabel">Windows app</div>
      <div class="setCard"><button class="formRow rowButton">
        <span class="rowText"><span class="appLabel"></span><small class="appNote" role="status"></small></span>
      </button></div>`;
    groups[groups.length - 1].after(group);
    shown.push(group.querySelector("button"));
  }
  for (const button of shown) {
    button.type = "button";
    button.addEventListener("click", () => send("update"));
  }

  window.showAppUpdate = (label, note) => {
    for (const button of shown) {
      button.querySelector(".appLabel").textContent = label;
      button.querySelector(".appNote").textContent = note;
    }
  };
  // a newer page loads by itself right after opening; once someone is using the page, they choose when
  let used = false;
  for (const type of ["pointerdown", "keydown", "wheel"]) {
    addEventListener(type, () => { used = true; }, { capture: true, passive: true });
  }
  window.siteUpdated = () => {
    if (!used && !currentSong) return location.reload();
    showToast("Tracker Player has been updated.", { sticky: true, actionLabel: "Reload", onAction: () => location.reload() });
  };

  // the taskbar preview's middle button is play or pause
  const player = document.getElementById("player");
  const tellSound = () => send(player.paused ? "paused" : "playing");
  for (const type of ["play", "pause", "ended", "emptied"]) player.addEventListener(type, tellSound);
  tellSound();
  send("state");
});
