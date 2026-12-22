(function () {
  const allSections = [...(window.VALTRO_GUIDES || []), ...(window.VALTRO_SETTINGS || [])];
  const sidebar = document.getElementById("docsSidebar");
  const docCat = document.getElementById("docCategory");
  const docTitle = document.getElementById("docTitle");
  const docLead = document.getElementById("docLead");
  const docBody = document.getElementById("docBody");
  const docPager = document.getElementById("docPager");
  const docToc = document.getElementById("docToc");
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
        if (b.callout) md += `> ${stripHtml(b.callout)}\n\n`;
        if (b.steps) b.steps.forEach((s, i) => { md += `${i + 1}. ${stripHtml(s)}\n`; });
        if (b.items) for (const item of b.items) md += `- ${stripHtml(item)}\n`;
        if (b.code) md += `\n\`\`\`text\n${b.code}\n\`\`\`\n`;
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
    for (const s of allSections) (groups[s.category] = groups[s.category] || []).push(s);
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
    const tocItems = [];
    if (sec.blocks) {
      sec.blocks.forEach((b, idx) => {
        const hid = `h-${idx}`;
        tocItems.push({ id: hid, label: b.heading });
        html += `<h2 id="${hid}">${b.heading}</h2>`;
        if (b.callout) html += `<div class="doc-callout">${b.callout}</div>`;
        if (b.steps) {
          html += `<div class="doc-steps">${b.steps.map((s, i) => `<div class="doc-step"><span class="step-num">${i + 1}</span><div>${s}</div></div>`).join("")}</div>`;
        }
        if (b.items) html += `<ul>${b.items.map((i) => `<li>${i}</li>`).join("")}</ul>`;
        if (b.code) html += `<pre class="doc-code">${b.code}</pre>`;
      });
    }
    if (sec.rows) {
      tocItems.push({ id: "h-table", label: "All Settings" });
      html += `<h2 id="h-table">Settings Reference</h2><table class="set-table"><thead><tr><th>Key</th><th>Type</th><th>Default</th><th>What it does</th></tr></thead><tbody>`;
      for (const [k, t, d, desc] of sec.rows) {
        html += `<tr><td><code>${k}</code></td><td>${t}</td><td><code>${d}</code></td><td>${desc}</td></tr>`;
      }
      html += `</tbody></table>`;
    }
    docBody.innerHTML = html;
    docToc.innerHTML = `<h4>On This Page</h4>` + tocItems.map((t) => `<a href="#${t.id}" data-toc="${t.id}">${t.label}</a>`).join("");
    docToc.querySelectorAll("[data-toc]").forEach((a) => {
      a.onclick = (e) => {
        e.preventDefault();
        document.getElementById(a.getAttribute("data-toc"))?.scrollIntoView({ behavior: "smooth" });
      };
    });
    const idx = allSections.findIndex((s) => s.id === sec.id);
    const prev = idx > 0 ? allSections[idx - 1] : null;
    const next = idx < allSections.length - 1 ? allSections[idx + 1] : null;
    docPager.innerHTML =
      (prev ? `<button class="pager-btn" data-go="${prev.id}" type="button">← ${prev.title}</button>` : `<span></span>`) +
      (next ? `<button class="pager-btn" data-go="${next.id}" type="button">${next.title} →</button>` : `<span></span>`);
    docPager.querySelectorAll("[data-go]").forEach((b) => {
      b.onclick = () => selectSection(b.getAttribute("data-go"), true);
    });
    renderSidebar();
  }

  function selectSection(id, pushHash) {
    const found = allSections.find((s) => s.id === id) || allSections[0];
    if (pushHash) history.replaceState(null, "", `#${found.id}`);
    renderSection(found);
    window.scrollTo({ top: 0, behavior: "smooth" });
  }

  function runSearch(q) {
    const needle = q.trim().toLowerCase();
    if (!needle) {
      searchResults.classList.remove("open");
      return;
    }
    const matches = allSections
      .filter((s) => (s.title + " " + s.lead + " " + toMarkdown(s)).toLowerCase().includes(needle))
      .map((s) => ({ id: s.id, title: s.title, sub: s.category }));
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

  function buildAiPrompt(sec) {
    return `You are helping a user with Valtro (Windows 10 & 11 Dynamic Island, Radial Widget Wheel, Smart Glass Dock & Phone Companion).\nSource: ${location.href}\n\nRead this documentation section and answer questions or help configure it:\n\n${toMarkdown(sec)}`;
  }

  document.getElementById("btnCopyMd").onclick = async () => {
    await navigator.clipboard.writeText(toMarkdown(active));
    showToast("Copied section as Markdown (.md)");
  };

  document.getElementById("btnChatGpt").onclick = () => {
    window.open(`https://chatgpt.com/?q=${encodeURIComponent(buildAiPrompt(active))}`, "_blank", "noopener");
  };

  document.getElementById("btnClaude").onclick = () => {
    window.open(`https://claude.ai/new?q=${encodeURIComponent(buildAiPrompt(active))}`, "_blank", "noopener");
  };

  document.getElementById("btnGemini").onclick = async () => {
    const prompt = buildAiPrompt(active);
    await navigator.clipboard.writeText(prompt);
    showToast("Prompt copied! Press Ctrl+V in Gemini");
    window.open(`https://gemini.google.com/app?q=${encodeURIComponent(prompt)}`, "_blank", "noopener");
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
