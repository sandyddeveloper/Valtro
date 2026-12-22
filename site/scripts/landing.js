(function () {
  const modes = {
    island: {
      island: '<span><span class="stage-dot"></span>Now Playing · Midnight Synth</span><span>11:00 PM · 84%</span>',
      title: 'Dynamic Island Hub',
      desc: 'Auto-resizing live pill with music & lyrics, Camera/Mic privacy dot, Focus ring, AI quick-prompt bar, 8K daily wallpaper, and File Shelf — one hover away.',
      dock: '<span class="dock-pill"><svg class="ic" viewBox="0 0 24 24"><rect x="3" y="3" width="7" height="7"/><rect x="14" y="3" width="7" height="7"/><rect x="3" y="14" width="7" height="7"/><rect x="14" y="14" width="7" height="7"/></svg>Start</span><span class="dock-pill"><svg class="ic" viewBox="0 0 24 24"><circle cx="11" cy="11" r="8"/><path d="m21 21-4.3-4.3"/></svg>Search</span><span class="dock-pill"><svg class="ic" viewBox="0 0 24 24"><path d="M22 19a2 2 0 0 1-2 2H4a2 2 0 0 1-2-2V5a2 2 0 0 1 2-2h5l2 3h9a2 2 0 0 1 2 2z"/></svg>Files</span><span class="dock-pill"><svg class="ic" viewBox="0 0 24 24"><circle cx="12" cy="12" r="10"/><path d="M2 12h20"/></svg>Edge</span><span>|</span><span>100%</span>',
      rightShow: false
    },
    wheel: {
      island: '<span><span class="stage-dot"></span>Radial Widget Wheel · Lens Active</span><span>66 FPS · 65°C</span>',
      title: 'Centered Half-Circle Widget Wheel',
      desc: 'Hover screen edge or press your shortcut to open connected telemetry modals (FPS/Thermals, Network/Ping, Gold/Silver/Sensex/Nifty, Bluetooth Grid, Eye Care, Dev Ports) with paper-fold merge back into the Pill.',
      dock: '<span class="dock-pill">Vitals</span><span class="dock-pill">Network</span><span class="dock-pill">Markets</span><span class="dock-pill">Bluetooth</span><span class="dock-pill">Eye Care</span><span class="dock-pill">Dev Ports</span>',
      rightShow: false
    },
    autohide: {
      island: '<span><span class="stage-dot"></span>IDE Open · Auto-Hide Active</span><span>23:00</span>',
      title: 'Smart App-Aware Auto-Hide',
      desc: 'Fixed when your desktop is clear. Automatically tucks when any application opens and slides back smoothly when you hover the edge.',
      dock: '<span style="opacity:0.65">Dock tucked under open app — hover bottom edge to reveal</span>',
      rightShow: false
    },
    vertical: {
      island: '<span><span class="stage-dot"></span>Vertical Dock Mode</span><span>Right Edge</span>',
      title: 'Right-Center Launcher → Vertical Dock',
      desc: 'Click the centred glass pill on the right edge whenever an app is open to pop open your full taskbar vertically on the right side.',
      dock: '<span style="opacity:0.65">Bottom dock moved vertically to the right edge</span>',
      rightShow: true
    },
    phone: {
      island: '<span><span class="stage-dot"></span>Phone Connected · Wi-Fi LAN</span><span>92% +</span>',
      title: 'Browser QR & Valtro Mobile Sync',
      desc: 'Scan Browser QR with Google Lens for instant file upload/download, or pair Valtro Mobile APK for notifications, calls & remote media.',
      dock: '<span class="dock-pill"><svg class="ic" viewBox="0 0 24 24"><rect x="5" y="2" width="14" height="20" rx="2"/><line x1="12" y1="18" x2="12.01" y2="18"/></svg>Phone</span><span class="dock-pill"><svg class="ic" viewBox="0 0 24 24"><path d="M22 19a2 2 0 0 1-2 2H4a2 2 0 0 1-2-2V5a2 2 0 0 1 2-2h5l2 3h9a2 2 0 0 1 2 2z"/></svg>Downloads</span><span>|</span><span>Wi-Fi Sync</span>',
      rightShow: false
    }
  };

  const islandEl = document.getElementById("stageIsland");
  const titleEl = document.getElementById("stageTitle");
  const descEl = document.getElementById("stageDesc");
  const dockEl = document.getElementById("stageDock");
  const rightEl = document.getElementById("stageRight");

  document.querySelectorAll("[data-stage]").forEach((btn) => {
    btn.onclick = () => {
      document.querySelectorAll("[data-stage]").forEach((b) => b.classList.remove("active"));
      btn.classList.add("active");
      const m = modes[btn.getAttribute("data-stage")];
      islandEl.innerHTML = m.island;
      titleEl.textContent = m.title;
      descEl.textContent = m.desc;
      dockEl.innerHTML = m.dock;
      rightEl.style.opacity = m.rightShow ? "1" : "0.35";
    };
  });
})();
