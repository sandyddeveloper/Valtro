(function () {
  const allSections = [...(window.VALTRO_GUIDES || []), ...(window.VALTRO_SETTINGS || [])];
  const sidebar = document.getElementById("docsSidebar");
  const docCat = document.getElementById("docCategory");
  const docTitle = document.getElementById("docTitle");
  const docLead = document.getElementById("docLead");
  const docBody = document.getElementById("docBody");
  const searchInput = document.getElementById("docSearch");
  const searchResults = document.getElementById("searchResults");
  const toastEl = document.getElementById("toast");

  let active = allSections[0];

  function showToast(msg) {
    toastEl.textContent = msg;
    toastEl.classList.add("show");
    clearTimeout(toastEl._t);
    toastEl._t = setTimeout(() => toastEl.classList.remove("show"), 2400);
  }

  function stripHtml(html) {
    const tmp = document.createElement("div");
    tmp.innerHTML = html;
    return tmp.textContent || tmp.innerText || "";
  }

  function toMarkdown(sec) {
    let md = `# ${sec.title}\n\n> ${sec.lead}\n\n`;
    if (sec.blocks) {
      for (const b of sec.blocks) {
        md += `## ${b.heading}\n\n`;
        for (const item of b.items) md += `- ${stripHtml(item)}\n`;
        md += "\n";
      }
    }
    if (sec.rows) {
      md += `| Setting Key | Type | Default | Description |\n| :--- | :--- | :--- | :--- |\n`;
      for (const [k, t, d, desc] of sec.rows) {
        md += `| \`${k}\` | ${t} | \`${d}\` | ${desc} |\n`;
      }
    }
    return md.trim();
  }

  function renderSidebar() {
    const groups = {};
    for (const s of allSections) {
      (groups[s.category] = groups[s.category] || []).push(s);
    }
    sidebar.innerHTML = "";
    for (const [cat, list] of Object.entries(groups)) {
      const box = document.createElement("div");
      box.className = "side-group";
      const lbl = document.createElement("div");
      lbl.className = "side-label";
      lbl.textContent = cat;
      box.appendChild(lbl);
      for (const s of list) {
        const btn = document.createElement("button");
        btn.type = "button";
        btn.className = "side-link" + (s.id === active.id ? " active" : "");
        btn.textContent = s.title;
        btn.onclick = () => selectSection(s.id, true);
        box.appendChild(btn);
      }
      sidebar.appendChild(box);
    }
  }

  function renderSection(sec) {
    active = sec;
    docCat.textContent = sec.category;
    docTitle.textContent = sec.title;
    docLead.textContent = sec.lead;
    let html = "";
    if (sec.blocks) {
      for (const b of sec.blocks) {
        html += `<h2>${b.heading}</h2><ul>${b.items.map((i) => `<li>${i}</li>`).join("")}</ul>`;
      }
    }
    if (sec.rows) {
      html += `<table class="set-table"><thead><tr><th>Key</th><th>Type</th><th>Default</th><th>What it does</th></tr></thead><tbody>`;
      for (const [k, t, d, desc] of sec.rows) {
        html += `<tr><td><code>${k}</code></td><td>${t}</td><td><code>${d}</code></td><td>${desc}</td></tr>`;
      }
      html += `</tbody></table>`;
    }
    docBody.innerHTML = html;
    renderSidebar();
  }

  function selectSection(id, pushHash) {
    const found = allSections.find((s) => s.id === id) || allSections[0];
    if (pushHash) history.replaceState(null, "", `#${found.id}`);
    renderSection(found);
  }

  function runSearch(q) {
    const needle = q.trim().toLowerCase();
    if (!needle) {
      searchResults.classList.remove("open");
      return;
    }
    const matches = [];
    for (const s of allSections) {
      const text = (s.title + " " + s.lead + " " + toMarkdown(s)).toLowerCase();
      if (text.includes(needle)) {
        matches.push({ id: s.id, title: s.title, sub: s.category });
      }
    }
    searchResults.innerHTML = matches.length
      ? matches.map((m) => `<a class="search-item" data-id="${m.id}"><strong>${m.title}</strong><span>${m.sub}</span></a>`).join("")
      : `<div class="search-item"><strong>No matching docs found</strong><span>Try taskbar, phone, autohide, right_handle...</span></div>`;
    searchResults.classList.add("open");
    searchResults.querySelectorAll("[data-id]").forEach((el) => {
      el.onclick = () => {
        selectSection(el.getAttribute("data-id"), true);
        searchResults.classList.remove("open");
        searchInput.value = "";
      };
    });
  }

  document.getElementById("btnCopyMd").onclick = async () => {
    await navigator.clipboard.writeText(toMarkdown(active));
    showToast("Copied section as Markdown (.md)");
  };

  document.getElementById("btnChatGpt").onclick = () => {
    const prompt = `Explain and help me configure this Valtro documentation section:\n\n${toMarkdown(active)}`;
    window.open(`https://chatgpt.com/?q=${encodeURIComponent(prompt)}`, "_blank", "noopener");
  };

  document.getElementById("btnGemini").onclick = async () => {
    const prompt = `Explain and help me configure this Valtro documentation section:\n\n${toMarkdown(active)}`;
    await navigator.clipboard.writeText(prompt);
    showToast("Markdown prompt copied — paste into Gemini!");
    window.open("https://gemini.google.com/app", "_blank", "noopener");
  };

  searchInput.addEventListener("input", (e) => runSearch(e.target.value));
  document.addEventListener("keydown", (e) => {
    if ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === "k") {
      e.preventDefault();
      searchInput.focus();
    } else if (e.key === "Escape") {
      searchResults.classList.remove("open");
    }
  });
  document.addEventListener("click", (e) => {
    if (!e.target.closest(".search-wrap")) searchResults.classList.remove("open");
  });

  const initialId = location.hash ? location.hash.slice(1) : allSections[0].id;
  selectSection(initialId, false);
})();
