/*
  "Report a problem": a short form in Settings and in the menu of the song that plays.
  What is sent is on the form itself. The server side is server-reports.js.
*/
(function () {
  const esc = text => String(text).replace(/[&<>"']/g, c => ({ "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;", "'": "&#39;" }[c]));
  let draft = "";
  let contact = "";

  function where() {
    const app = /TrackerPlayer[^ ]*/i.exec(navigator.userAgent)?.[0];
    return `${app || "Site"}, ${isDesktop ? "desktop" : "phone"} layout, ${navigator.userAgent}`.slice(0, 200);
  }

  function sheet() {
    let el = document.getElementById("reportSheet");
    if (el) return el;
    el = document.createElement("div");
    el.id = "reportSheet";
    el.className = "modalOverlay";
    el.setAttribute("role", "dialog");
    el.setAttribute("aria-label", "Report a problem");
    el.innerHTML = `
      <div class="modalBox">
        <div class="sheetGrabber"></div>
        <div class="modalHeader">
          <h2>Report a problem</h2>
          <button class="closeBtn" type="button" aria-label="Close"><svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.4" stroke-linecap="round"><path d="M6.5 6.5l11 11M17.5 6.5l-11 11"/></svg></button>
        </div>
        <form class="acctForm">
          <textarea class="acctInput" name="text" rows="5" maxlength="1500" aria-label="What went wrong" placeholder="What went wrong?" required></textarea>
          <input class="acctInput" name="contact" maxlength="80" autocomplete="off" autocapitalize="none" spellcheck="false" aria-label="Discord name, if you want an answer" placeholder="Discord name, if you want an answer">
          <label class="reportSong" hidden><input type="checkbox" name="withSong" checked><span></span></label>
          <p class="acctText reportNote"></p>
          <p class="acctError" role="alert"></p>
          <button class="acctPrimary" type="submit">Send report</button>
        </form>
      </div>`;
    document.body.appendChild(el);
    el.addEventListener("click", event => { if (event.target === el) closeModal("reportSheet"); });
    el.querySelector(".closeBtn").onclick = () => closeModal("reportSheet");
    return el;
  }

  window.openReport = function (about) {
    const el = sheet();
    const form = el.querySelector("form");
    const song = about || currentSong || null;
    const at = song === currentSong ? Math.round(document.getElementById("player").currentTime || 0) : 0;
    const send = form.querySelector("[type=submit]");
    const problem = form.querySelector(".acctError");

    form.text.value = draft;
    form.contact.value = contact;
    form.withSong.checked = true;
    form.querySelector(".reportSong").hidden = !song;
    if (song) form.querySelector(".reportSong span").innerHTML = `Include the song: <b>${esc(displaySongName(song))}</b>`;
    form.querySelector(".reportNote").textContent = `Also sends ${window.trackerAccount?.username ? "your username and " : ""}which app or browser you use.`;
    problem.textContent = "";

    // closing the form by accident must not lose what was typed
    form.oninput = () => { draft = form.text.value; contact = form.contact.value; };
    form.onsubmit = async event => {
      event.preventDefault();
      if (send.disabled) return;
      send.disabled = true;
      send.textContent = "Sending...";
      problem.textContent = "";
      const res = await trackerApi("/api/reports", { body: {
        text: form.text.value, contact: form.contact.value, app: where(),
        song: song && form.withSong.checked ? { name: song.name, artist: songArtistName(song), era: song.era, section: song.section, link: song.link, at } : null
      } });
      send.disabled = false;
      send.textContent = "Send report";
      if (!res.ok) { problem.textContent = res.data.error || "It could not be sent. Try again."; return; }
      draft = "";
      closeModal("reportSheet");
      showToast("Report sent. Thanks");
    };
    openModal("reportSheet");
    if (isDesktop) form.text.focus();
  };

  const style = document.createElement("style");
  style.textContent = `
    #reportSheet textarea { resize: vertical; min-height: 120px; line-height: 1.45; }
    #reportSheet .acctInput::placeholder { color: var(--muted, #aaa); opacity: 1; }
    .reportSong { display: flex; align-items: center; gap: 12px; min-height: 44px; font-size: 14px; line-height: 1.4; color: var(--muted, #aaa); cursor: pointer; }
    .reportSong[hidden] { display: none; }
    .reportSong b { color: var(--text, #fff); }
    .reportSong input { flex: none; width: 20px; height: 20px; margin: 0; accent-color: var(--green, #4ce364); }
    #reportSheet .reportNote { margin: 0; }
  `;
  document.head.appendChild(style);
})();
