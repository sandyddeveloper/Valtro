(() => {
  'use strict';

  const reduced = window.matchMedia('(prefers-reduced-motion: reduce)').matches;

  // --- Dropdown menu ---
  const menuBtn = document.getElementById('menuToggle');
  const menuDrop = document.getElementById('navDropdown');
  const closeMenu = () => {
    if (!menuDrop || !menuBtn) return;
    menuDrop.classList.remove('open');
    menuBtn.setAttribute('aria-expanded', 'false');
  };
  if (menuBtn && menuDrop) {
    menuBtn.addEventListener('click', (e) => {
      e.stopPropagation();
      const open = menuDrop.classList.toggle('open');
      menuBtn.setAttribute('aria-expanded', String(open));
    });
    document.addEventListener('pointerdown', (e) => {
      if (!menuDrop.contains(e.target) && !menuBtn.contains(e.target)) closeMenu();
    });
    document.addEventListener('keydown', (e) => {
      if (e.key === 'Escape') closeMenu();
    });
    menuDrop.querySelectorAll('a').forEach((a) => a.addEventListener('click', closeMenu));
  }

  // --- Scroll-linked active nav highlight + reveal ---
  const chapters = ['overview', 'design', 'architecture', 'download'];
  const navLinks = [...document.querySelectorAll('.primary-nav a[href^="#"]')];
  const updateNav = () => {
    let current = 'overview';
    for (const id of chapters) {
      const el = document.getElementById(id);
      if (el && el.getBoundingClientRect().top < window.innerHeight * 0.35) current = id;
    }
    navLinks.forEach((a) => {
      if (a.getAttribute('href') === '#' + current) a.setAttribute('aria-current', 'location');
      else a.removeAttribute('aria-current');
    });
  };
  window.addEventListener('scroll', updateNav, { passive: true });
  updateNav();

  const revObs = new IntersectionObserver(
    (entries) => {
      entries.forEach((e) => {
        if (e.isIntersecting) {
          e.target.classList.add('arrived');
          revObs.unobserve(e.target);
        }
      });
    },
    { rootMargin: '0px 0px -6% 0px' },
  );
  document.querySelectorAll('.reveal').forEach((el) => revObs.observe(el));

  // --- Number count-up animation (FORM 01 NumberLift) ---
  document.querySelectorAll('[data-count]').forEach((node) => {
    const target = Number(node.dataset.count);
    const decimals = Number(node.dataset.decimals || 0);
    if (reduced || Number.isNaN(target)) return;
    const obs = new IntersectionObserver(([entry]) => {
      if (!entry.isIntersecting) return;
      obs.disconnect();
      const start = performance.now();
      const tick = (now) => {
        const p = Math.min(1, (now - start) / 950);
        const val = target * (1 - Math.pow(1 - p, 4));
        node.textContent = val.toFixed(decimals);
        if (p < 1) requestAnimationFrame(tick);
      };
      requestAnimationFrame(tick);
    });
    obs.observe(node);
  });

  // --- Hero Showcase Gallery + 3D Drag Tilt ---
  const slideNames = ['01 / Dynamic Island', '02 / Widget Wheel', '03 / Notes & Sticky Todo', '04 / Smart Glass Dock'];
  const slides = [...document.querySelectorAll('.stage-slide')];
  const sceneLabel = document.getElementById('sceneLabel');
  const railText = document.getElementById('railText');
  const railFill = document.getElementById('railFill');
  let slideIdx = 0;
  const setSlide = (next) => {
    slideIdx = (next + slides.length) % slides.length;
    slides.forEach((s, i) => {
      const on = i === slideIdx;
      s.classList.toggle('active', on);
      s.setAttribute('aria-hidden', String(!on));
    });
    if (sceneLabel) sceneLabel.textContent = slideNames[slideIdx];
    if (railText) railText.textContent = `0${slideIdx + 1} / 0${slides.length}`;
    if (railFill) railFill.style.transform = `translateX(${slideIdx * 100}%)`;
  };
  document.getElementById('prevSlide')?.addEventListener('click', () => setSlide(slideIdx - 1));
  document.getElementById('nextSlide')?.addEventListener('click', () => setSlide(slideIdx + 1));

  const heroStage = document.getElementById('heroStage');
  const tiltRig = document.getElementById('tiltRig');
  if (heroStage && tiltRig && !reduced) {
    let dragging = false;
    let startX = 0;
    let startY = 0;
    let rx = 6;
    let ry = -8;
    const applyTilt = (nx, ny) => {
      tiltRig.style.setProperty('--rx', nx.toFixed(2) + 'deg');
      tiltRig.style.setProperty('--ry', ny.toFixed(2) + 'deg');
    };
    heroStage.addEventListener('pointerdown', (e) => {
      if (e.target.closest('button, a')) return;
      dragging = true;
      startX = e.clientX;
      startY = e.clientY;
      tiltRig.classList.add('dragging');
      heroStage.setPointerCapture(e.pointerId);
    });
    heroStage.addEventListener('pointermove', (e) => {
      if (dragging) {
        const dx = e.clientX - startX;
        const dy = e.clientY - startY;
        ry = Math.max(-22, Math.min(22, -8 + dx * 0.12));
        rx = Math.max(-14, Math.min(16, 6 - dy * 0.09));
        applyTilt(rx, ry);
      } else {
        const rect = heroStage.getBoundingClientRect();
        const px = (e.clientX - rect.left) / rect.width - 0.5;
        const py = (e.clientY - rect.top) / rect.height - 0.5;
        applyTilt(5 - py * 8, -4 + px * 12);
      }
    });
    const endDrag = () => {
      dragging = false;
      tiltRig.classList.remove('dragging');
    };
    heroStage.addEventListener('pointerup', endDrag);
    heroStage.addEventListener('pointercancel', endDrag);
    heroStage.addEventListener('pointerleave', () => {
      if (!dragging) applyTilt(6, -8);
    });
  }

  // Interactive Widget Wheel label on hover
  const wheelLabel = document.getElementById('wheelCoreLabel');
  const wheelNodes = [...document.querySelectorAll('.wheel-node')];
  wheelNodes.forEach((n) => {
    n.addEventListener('mouseenter', () => {
      wheelNodes.forEach((x) => x.classList.remove('lit'));
      n.classList.add('lit');
      if (wheelLabel) wheelLabel.textContent = n.dataset.label || 'Widgets';
    });
  });

  // --- Interactive Surface Studio (Dark Card) ---
  const studioPreview = document.getElementById('studioPreview');
  const studioDock = document.getElementById('studioDock');
  const studioDockWrap = document.getElementById('studioDockWrap');
  const particles = document.getElementById('studioParticles');
  if (particles) {
    for (let i = 0; i < 20; i++) {
      const p = document.createElement('i');
      p.style.left = (Math.random() * 100).toFixed(1) + '%';
      p.style.animationDuration = (4 + Math.random() * 5).toFixed(2) + 's';
      p.style.animationDelay = (-Math.random() * 6).toFixed(2) + 's';
      particles.appendChild(p);
    }
  }
  document.querySelectorAll('[data-dock-style]').forEach((btn) => {
    btn.addEventListener('click', () => {
      document.querySelectorAll('[data-dock-style]').forEach((b) => b.setAttribute('aria-pressed', String(b === btn)));
      if (studioDock) studioDock.dataset.style = btn.dataset.dockStyle;
    });
  });
  document.querySelectorAll('[data-tone-pick]').forEach((btn) => {
    btn.addEventListener('click', () => {
      document.querySelectorAll('[data-tone-pick]').forEach((b) => b.setAttribute('aria-pressed', String(b === btn)));
      if (studioPreview) studioPreview.dataset.tone = btn.dataset.tonePick;
    });
  });
  document.querySelectorAll('[data-fx-pick]').forEach((btn) => {
    btn.addEventListener('click', () => {
      document.querySelectorAll('[data-fx-pick]').forEach((b) => b.setAttribute('aria-pressed', String(b === btn)));
      if (studioPreview) studioPreview.dataset.fx = btn.dataset.fxPick;
    });
  });
  document.getElementById('toggleAutoHide')?.addEventListener('click', (e) => {
    const btn = e.currentTarget;
    const on = btn.getAttribute('aria-pressed') !== 'true';
    btn.setAttribute('aria-pressed', String(on));
    studioDockWrap?.classList.toggle('hidden', on);
  });
  document.getElementById('toggleVertical')?.addEventListener('click', (e) => {
    const btn = e.currentTarget;
    const on = btn.getAttribute('aria-pressed') !== 'true';
    btn.setAttribute('aria-pressed', String(on));
    studioPreview?.classList.toggle('show-vdock', on);
  });

  // --- Architecture Cutaway Slider & Hotspots ---
  const cutaway = document.getElementById('cutawayStage');
  const scanner = document.getElementById('shellSlider');
  let manualScan = false;
  const setShell = (val) => {
    const clamped = Math.max(0, Math.min(100, Number(val)));
    if (cutaway) cutaway.style.setProperty('--shell', clamped + '%');
    if (scanner) scanner.value = String(clamped);
  };
  scanner?.addEventListener('input', (e) => {
    manualScan = true;
    setShell(e.target.value);
  });
  if (cutaway && !reduced) {
    window.addEventListener(
      'scroll',
      () => {
        if (manualScan) return;
        const rect = cutaway.getBoundingClientRect();
        const pct = ((rect.top / window.innerHeight) - 0.12) * 145;
        setShell(pct);
      },
      { passive: true },
    );
  }

  const archDetails = [
    ['Direct2D Engine', 'Native Rust + GPU-accelerated Direct2D rendering with zero Electron or Chromium runtime overhead. Every pill, dock, wheel, and sticky card draws crisp at any monitor DPI.'],
    ['Radial Wheel & Fold', 'A centered Option A 6-node Widget Wheel for Markets, System Vitals, Network, Bluetooth Fast Switch & Live Battery, Eye Care, and Dev Ports — with reorderable nodes, keyboard navigation, and fast paper-fold merge animations.'],
    ['Adaptive Win 10 & 11', 'One universal executable detects your Windows build at runtime, choosing DWM HostBackdrop on Windows 11 and smooth Acrylic/Mica fallback on Windows 10 (2004+).'],
    ['Zero-Cloud Phone Sync', 'Local Wi-Fi companion encrypted with AES-256-GCM plus instant Browser QR downloads over LAN. Share Shelf files, mirror notifications, or browse phone folders with zero cloud accounts.'],
  ];
  const archTitle = document.getElementById('archTitle');
  const archText = document.getElementById('archText');
  const selectArch = (idx) => {
    manualScan = true;
    setShell(idx === 0 ? 18 : 28);
    document.querySelectorAll('[data-arch]').forEach((b) => {
      b.setAttribute('aria-pressed', String(Number(b.dataset.arch) === idx));
    });
    if (archTitle) archTitle.textContent = archDetails[idx][0];
    if (archText) archText.textContent = archDetails[idx][1];
  };
  document.querySelectorAll('[data-arch]').forEach((btn) => {
    btn.addEventListener('click', () => selectArch(Number(btn.dataset.arch)));
  });

  // --- Interactive Footprint & Setup Advisor ---
  const estOutput = document.getElementById('estOutput');
  const estSub = document.getElementById('estSub');
  const estBtn = document.getElementById('estBtn');
  const osPick = document.getElementById('estOs');
  const edPick = document.getElementById('estEdition');
  const featChecks = [...document.querySelectorAll('[data-ram]')];
  const editions = {
    setup: { label: 'Download Valtro-Setup.exe', href: 'https://github.com/sandyddeveloper/Valtro/releases/latest/download/Valtro-Setup.exe', size: '6.0 MB' },
    portable: { label: 'Download Portable ZIP', href: 'https://github.com/sandyddeveloper/Valtro/releases/latest/download/Valtro-portable-x64.zip', size: '2.9 MB zip' },
    msix: { label: 'Download Store MSIX', href: 'https://github.com/sandyddeveloper/Valtro/releases/latest/download/Valtro-Store-1.3.9.msix', size: 'Store bundle' },
  };
  const updateAdvisor = () => {
    let mb = 16;
    if (osPick?.value === 'win10') mb += 2;
    featChecks.forEach((c) => {
      if (c.checked) mb += Number(c.dataset.ram || 0);
    });
    const ed = editions[edPick?.value || 'setup'] || editions.setup;
    if (estOutput) estOutput.innerHTML = `${mb} <small>MB RAM</small>`;
    if (estSub) estSub.textContent = `Idle memory · ${ed.size} · ${osPick?.value === 'win10' ? 'Win 10 (2004+)' : 'Win 11'}`;
    if (estBtn) {
      estBtn.textContent = ed.label;
      estBtn.href = ed.href;
    }
  };
  osPick?.addEventListener('change', updateAdvisor);
  edPick?.addEventListener('change', updateAdvisor);
  featChecks.forEach((c) => c.addEventListener('change', updateAdvisor));
  updateAdvisor();

  // --- Specifications Category Switcher ---
  const specData = {
    desktop: [
      ['Runtime & Rendering', [['Language', 'Pure Rust (release LTO)'], ['Graphics API', 'Direct2D + DirectWrite + DWM'], ['Binary size', '6.0 MB single executable'], ['Supported OS', 'Windows 10 (build 19041+) & Windows 11']]],
      ['Surfaces & Productivity', [['Dynamic Island', 'Auto-resizing live pill, Meeting Mode, Soundscapes, Focus ring'], ['Widget Wheel', 'Option A hub: Markets, Vitals, Network, BT Live Battery, Eye Care, Dev'], ['Notifications & Shortcuts', 'Option B glass toasts with weather + Dynamic Custom Global Shortcuts'], ['Desktop Apps & Notes', 'Smart Open With sheet, clickable note checklists, multi-sticky paper']]],
    ],
    phone: [
      ['Connectivity & Sharing', [['Transport', 'Direct LAN Wi-Fi (no cloud required)'], ['Encryption', 'AES-256-GCM authenticated frames'], ['Browser QR', 'Token-protected Chrome/Safari Shelf download'], ['Companion APK', 'Android notifications, calls, media & folder browse']]],
      ['Audio & Discovery', [['Call audio', 'Hybrid Bluetooth HFP routing'], ['Pairing', 'QR code scan or one-time link paste'], ['Updates', 'Persistent release keystore for in-place updates'], ['Storage', 'Local JSON beside app data directory']]],
    ],
    security: [
      ['Privacy & Integrity', [['Telemetry', 'None — zero tracking or analytics'], ['Account', 'None — works completely offline'], ['License', 'MIT Open Source'], ['Source & Releases', 'github.com/sandyddeveloper/Valtro']]],
      ['Adaptive Compatibility', [['Windows 11', 'HostBackdrop glass & rounded corners'], ['Windows 10 2004+', 'Smooth Acrylic/Mica fallback automatically'], ['Multi-Monitor', 'Per-monitor DPI & work-area tracking'], ['Auto-Updater', 'Built-in GitHub release checker & updater']]],
    ],
  };
  const specHost = document.getElementById('specAccordions');
  const renderSpecs = (key) => {
    if (!specHost) return;
    specHost.innerHTML = (specData[key] || specData.desktop)
      .map(
        ([title, rows], i) => `
      <details ${i === 0 ? 'open' : ''}>
        <summary>${title}<svg width="20" height="20" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.5" aria-hidden="true"><path d="M4 12h16M12 4v16"/></svg></summary>
        <dl>${rows.map(([k, v]) => `<div><dt>${k}</dt><dd>${v}</dd></div>`).join('')}</dl>
      </details>`,
      )
      .join('');
  };
  document.querySelectorAll('[data-spec-tab]').forEach((btn) => {
    btn.addEventListener('click', () => {
      document.querySelectorAll('[data-spec-tab]').forEach((b) => b.setAttribute('aria-pressed', String(b === btn)));
      renderSpecs(btn.dataset.specTab);
    });
  });
  renderSpecs('desktop');
})();
